import ApplicationServices
import XCTest
@testable import GoldendiveNativeCore

final class AXControlsTests: XCTestCase {
    private func tokenMatches(_ token: String, prefix: String) -> Bool {
        token.hasPrefix(prefix)
            && token.range(of: "^\(prefix)[a-zA-Z0-9-]{1,50}$", options: .regularExpression) != nil
    }

    func testControlsCandidatesLimitTableMetadataAndSecureExclusion() throws {
        var (session, _, _, _) = controlsFixture()
        let reply = controlsReply(
            &session, #"{"id":1,"op":"ax.controls","app":"Demo App"}"#
        )
        XCTAssertTrue(isJSONBool(reply["ok"], true))
        XCTAssertEqual(reply["op"] as? String, "ax.controls")
        XCTAssertEqual(reply["capture_id"] as? String, "c1")
        XCTAssertEqual(reply["table"] as? String, "t1")
        XCTAssertEqual(reply["controls_table"] as? String, "ui_c1")
        XCTAssertEqual(reply["budget_ms"] as? Int, 350)
        XCTAssertEqual(reply["candidate_ttl_ms"] as? Int, 45_000)
        XCTAssertEqual(reply["count"] as? Int, 3)
        XCTAssertEqual(reply["total_controls"] as? Int, 4)
        XCTAssertTrue(isJSONBool(reply["truncated"], true))
        let candidates = reply["candidates"] as? [[String: Any]] ?? []
        XCTAssertEqual(candidates.compactMap { $0["title"] as? String }, ["Save", "Delete", "Name"])
        XCTAssertEqual(candidates.compactMap { $0["ordinal"] as? Int }, [1, 2, 3])
        for candidate in candidates {
            let pick = candidate["pick_id"] as? String ?? ""
            XCTAssertTrue(tokenMatches(pick, prefix: "pick_"), pick)
            XCTAssertNil(candidate["value"])
            XCTAssertNotNil(candidate["n"])
        }
        XCTAssertNil(candidates[0]["dangerous"])
        XCTAssertEqual(candidates[1]["dangerous"] as? String, "delete")
        XCTAssertEqual((reply["elements"] as? [[String: Any]])?.count, 3)
        let encoded = String(data: try JSONSerialization.data(
            withJSONObject: reply, options: []
        ), encoding: .utf8) ?? ""
        XCTAssertFalse(encoded.contains("Password"))
        XCTAssertFalse(encoded.contains("secret child"))

        let table = controlsReply(
            &session, #"{"id":2,"op":"ax.controls.table","app":"Demo App"}"#
        )
        XCTAssertTrue(isJSONBool(table["ok"], true))
        XCTAssertEqual(table["op"] as? String, "ax.controls.table")
        XCTAssertEqual(table["capture_id"] as? String, "c2")
        XCTAssertEqual(table["controls_table"] as? String, "ui_c2")
        XCTAssertEqual(table["table_count"] as? Int, 1)
        let tables = table["tables"] as? [[String: Any]] ?? []
        XCTAssertEqual(tables.first?["role"] as? String, "table")
        XCTAssertEqual(tables.first?["title"] as? String, "Items")
        XCTAssertEqual(tables.first?["row_count"] as? Int, 2)
        XCTAssertEqual(tables.first?["column_count"] as? Int, 2)
        XCTAssertEqual(tables.first?["headers"] as? [String], ["Name", "Status"])
        let rows = tables.first?["rows"] as? [[String: Any]] ?? []
        XCTAssertEqual(rows.count, 2)
        let firstCells = rows.first?["cells"] as? [[String: Any]] ?? []
        XCTAssertEqual(firstCells.compactMap { $0["title"] as? String }, ["Name", "Status"])

        let query = controlsReply(&session, #"{"id":3,"op":"ax.query","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(query["ok"], true))
        XCTAssertEqual(query["op"] as? String, "ax.query")
        XCTAssertEqual(query["count"] as? Int, 3)
        XCTAssertEqual(query["capture_id"] as? String, "c3")
    }

    func testControlsBudgetTimeout() {
        let clock = FakeClock(step: 0.4)
        var (session, _, _, _) = controlsFixture(clock: clock)
        let reply = controlsReply(
            &session, #"{"id":1,"op":"ax.controls","app":"Demo App"}"#
        )
        XCTAssertEqual(reply["code"] as? String, "timeout")
        XCTAssertTrue((reply["error"] as? String)?.contains("350ms") == true)
    }

    func testControlsSelectionExpiryRequeryAndOwnerRules() {
        let clock = FakeClock()
        var (session, _, resolver, _) = controlsFixture(clock: clock)
        let first = controlsReply(
            &session, #"{"id":1,"op":"ax.controls","app":"Demo App"}"#
        )
        let save = candidate(first, named: "Save") ?? [:]
        let pick = save["pick_id"] as? String ?? ""
        let selected = controlsReply(
            &session, #"{"id":2,"op":"ax.controls","ordinal":1}"#
        )
        XCTAssertTrue(isJSONBool(selected["selected"], true))
        XCTAssertEqual(selected["pick_id"] as? String, pick)
        XCTAssertEqual(selected["ordinal"] as? Int, 1)
        XCTAssertEqual(selected["capture_id"] as? String, "c1")
        XCTAssertEqual(selected["controls_table"] as? String, "ui_c1")
        XCTAssertTrue(isJSONBool(selected["requery_required"], true))
        XCTAssertTrue(isJSONBool(selected["selection_is_authorization"], false))

        let reused = controlsReply(
            &session, #"{"id":3,"op":"ax.controls","choice":"\#(pick)"}"#
        )
        XCTAssertEqual(reused["code"] as? String, "stale")
        let staleCapture = controlsReply(
            &session, #"{"id":4,"op":"ax.query","capture_id":"c1"}"#
        )
        XCTAssertEqual(reused["code"] as? String, "stale")
        let unknownCapture = controlsReply(
            &session, #"{"id":5,"op":"ax.query","capture_id":"c99"}"#
        )
        XCTAssertEqual(unknownCapture["code"] as? String, "stale")

        let second = controlsReply(&session, #"{"id":6,"op":"ax.controls","app":"Demo App"}"#)
        XCTAssertEqual(second["capture_id"] as? String, "c2")
        clock.advance(46)
        let expired = controlsReply(
            &session, #"{"id":7,"op":"ax.controls","ordinal":1}"#
        )
        XCTAssertEqual(expired["code"] as? String, "stale")
        XCTAssertTrue((expired["error"] as? String)?.contains("expired") == true)

        let third = controlsReply(&session, #"{"id":8,"op":"ax.controls","app":"Demo App"}"#)
        XCTAssertEqual(third["capture_id"] as? String, "c3")
        resolver.results["Other"] = .found(
            AXResolvedApp(pid: 999, name: "Other", bundleID: "com.example.other")
        )
        let wrongOwner = controlsReply(
            &session,
            #"{"id":9,"op":"ax.query","app":"Other","capture_id":"c3"}"#
        )
        XCTAssertEqual(wrongOwner["code"] as? String, "stale")
        let rightOwner = controlsReply(
            &session,
            #"{"id":10,"op":"ax.query","app":"Demo App","capture_id":"c3"}"#
        )
        XCTAssertTrue(isJSONBool(rightOwner["ok"], true))
        let badOrdinal = controlsReply(
            &session, #"{"id":11,"op":"ax.controls","ordinal":9}"#
        )
        XCTAssertEqual(badOrdinal["code"] as? String, "invalid_args")
        let stalePick = controlsReply(
            &session, #"{"id":12,"op":"ax.controls","choice":"pick_nope-1"}"#
        )
        XCTAssertEqual(stalePick["code"] as? String, "stale")
    }

    func testControlsSecureSubtreeAndNoAXValueReads() throws {
        let app = FakeAXElement("app")
        let window = FakeAXElement("window")
        let button = FakeAXElement("button")
        let secure = FakeAXElement("secure")
        let secretChild = FakeAXElement("secretChild")
        let backend = FakeAXBackend(application: app)
        var point = CGPoint(x: 0, y: 0)
        let pointValue = AXValueCreate(.cgPoint, &point) as AnyObject
        var size = CGSize(width: 1000, height: 800)
        let sizeValue = AXValueCreate(.cgSize, &size) as AnyObject
        var buttonPoint = CGPoint(x: 10, y: 10)
        let buttonPointValue = AXValueCreate(.cgPoint, &buttonPoint) as AnyObject
        var buttonSize = CGSize(width: 60, height: 24)
        let buttonSizeValue = AXValueCreate(.cgSize, &buttonSize) as AnyObject
        backend.configure(app, [kAXMainWindowAttribute: .value(window as AnyObject)])
        backend.configure(
            window,
            [
                kAXRoleAttribute: .string("AXWindow"),
                kAXTitleAttribute: .string("Main"),
                kAXPositionAttribute: .value(pointValue),
                kAXSizeAttribute: .value(sizeValue)
            ],
            children: [button, secure]
        )
        backend.configure(
            button,
            [
                kAXRoleAttribute: .string("AXButton"),
                kAXTitleAttribute: .string("Save"),
                kAXPositionAttribute: .value(buttonPointValue),
                kAXSizeAttribute: .value(buttonSizeValue)
            ]
        )
        backend.configure(
            secure,
            [
                kAXRoleAttribute: .string("AXSecureTextField"),
                kAXTitleAttribute: .string("Password"),
                kAXValueAttribute: .string("hunter2")
            ],
            children: [secretChild]
        )
        backend.configure(secretChild, [kAXRoleAttribute: .string("AXStaticText")])
        let reader = SystemAXTreeReader(backend: backend)
        var (session, _, _, _) = controlsFixture(reader: reader)
        let reply = controlsReply(
            &session, #"{"id":1,"op":"ax.controls","app":"Demo App"}"#
        )
        XCTAssertTrue(isJSONBool(reply["ok"], true))
        XCTAssertEqual((reply["candidates"] as? [[String: Any]])?.first?["title"] as? String, "Save")
        let encoded = String(data: try JSONSerialization.data(
            withJSONObject: reply, options: []
        ), encoding: .utf8) ?? ""
        XCTAssertFalse(encoded.contains("Password"))
        XCTAssertFalse(encoded.contains("hunter2"))
        XCTAssertFalse(encoded.contains("secretChild"))
        let secureAttrs = backend.recordedAttributes(for: "secure")
        XCTAssertEqual(secureAttrs, ["AXRole"])
        XCTAssertTrue(backend.recordedAttributes(for: "secretChild").isEmpty)
        let allEvents = backend.events.joined(separator: "|")
        XCTAssertFalse(allEvents.contains(kAXValueAttribute))
        let table = controlsReply(
            &session, #"{"id":2,"op":"ax.controls.table","app":"Demo App"}"#
        )
        XCTAssertTrue(isJSONBool(table["ok"], true))
        XCTAssertEqual(backend.recordedAttributes(for: "secretChild"), [])
        XCTAssertFalse(backend.events.joined(separator: "|").contains(kAXValueAttribute))
    }

    func testControlsPermissionFailClosedBeforeReading() {
        var (session, _, _, _) = controlsFixture(accessibility: false)
        let reply = controlsReply(
            &session, #"{"id":1,"op":"ax.controls","app":"Demo App"}"#
        )
        XCTAssertEqual(reply["code"] as? String, "permission")
        let missing = controlsReply(&session, #"{"id":2,"op":"ax.controls"}"#)
        XCTAssertEqual(missing["code"] as? String, "permission")
    }
}
