import XCTest
@testable import GoldendiveNativeCore

final class AXAuthCardTests: XCTestCase {
    private let base = Date(timeIntervalSince1970: 1_700_000_000)

    private func card(
        id: String = "card-1",
        intent: AXDangerousIntent = .delete,
        target: String = "pick_c1-3",
        transcript: String = "Delete it.",
        mic: String = "mic-evidence-1",
        sentenceEnding: Bool = true,
        isFinal: Bool = true,
        createdAt: Date? = nil,
        expiresAt: Date? = nil,
        singleUse: Bool = true
    ) -> AXAuthorizationCard {
        let created = createdAt ?? base
        return AXAuthorizationCard(
            cardID: id, intent: intent, target: target,
            finalTranscript: transcript, microphoneEvidence: mic,
            sentenceEnding: sentenceEnding, isFinal: isFinal,
            createdAt: created, expiresAt: expiresAt ?? created.addingTimeInterval(60),
            singleUse: singleUse
        )
    }

    func testRegistryValidatesEvidenceFailClosed() throws {
        let registry = AXAuthCardRegistry()
        XCTAssertThrowsError(try registry.register(card(mic: ""))) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "denied")
        }
        XCTAssertThrowsError(try registry.register(card(sentenceEnding: false))) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "denied")
        }
        XCTAssertThrowsError(try registry.register(card(transcript: "Allow"))) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "denied")
        }
        XCTAssertThrowsError(try registry.register(card(isFinal: false))) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "denied")
        }
        XCTAssertThrowsError(try registry.register(card(singleUse: false))) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "invalid_args")
        }
        XCTAssertThrowsError(
            try registry.register(card(expiresAt: base.addingTimeInterval(-1)))
        ) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "invalid_args")
        }
        XCTAssertEqual(registry.pendingCount(), 0)
        XCTAssertNoThrow(try registry.register(card()))
        XCTAssertEqual(registry.pendingCount(), 1)
        XCTAssertThrowsError(try registry.register(card())) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "denied")
        }
        XCTAssertEqual(
            AXAuthorizationPolicy.hasSentenceEnding("允许本次。"), true
        )
        XCTAssertEqual(AXAuthorizationPolicy.hasSentenceEnding("allow"), false)
    }

    func testConsumeIsSingleUseAndChecksIntentTargetExpiry() throws {
        let registry = AXAuthCardRegistry()
        try registry.register(card(intent: .delete, target: "pick_c1-3"))
        XCTAssertThrowsError(try registry.consume(
            cardID: nil, intent: .delete, target: "pick_c1-3", now: base
        )) { error in
            let message = (error as? HelperOpError)?.message ?? ""
            XCTAssertTrue(message.contains("auth_card_required"))
            XCTAssertTrue(message.contains("not authorization"))
        }
        XCTAssertThrowsError(try registry.consume(
            cardID: "missing", intent: .delete, target: "pick_c1-3", now: base
        )) { error in
            XCTAssertEqual((error as? HelperOpError)?.message.contains("unknown"), true)
        }
        XCTAssertThrowsError(try registry.consume(
            cardID: "card-1", intent: .consume, target: "pick_c1-3", now: base
        )) { error in
            XCTAssertTrue((error as? HelperOpError)?.message.contains("intent") == true)
        }
        XCTAssertThrowsError(try registry.consume(
            cardID: "card-1", intent: .delete, target: "pick_c1-4", now: base
        )) { error in
            XCTAssertTrue((error as? HelperOpError)?.message.contains("target") == true)
        }
        let consumed = try registry.consume(
            cardID: "card-1", intent: .delete, target: "pick_c1-3", now: base
        )
        XCTAssertEqual(consumed.cardID, "card-1")
        XCTAssertThrowsError(try registry.consume(
            cardID: "card-1", intent: .delete, target: "pick_c1-3", now: base
        )) { error in
            XCTAssertTrue((error as? HelperOpError)?.message.contains("reused") == true)
        }
        XCTAssertEqual(registry.pendingCount(), 0)

        let expired = AXAuthCardRegistry()
        try expired.register(card(
            id: "expired", createdAt: base.addingTimeInterval(-120),
            expiresAt: base.addingTimeInterval(-1)
        ))
        XCTAssertThrowsError(try expired.consume(
            cardID: "expired", intent: .delete, target: "pick_c1-3", now: base
        )) { error in
            XCTAssertTrue((error as? HelperOpError)?.message.contains("expired") == true)
        }
    }

    func testClearPendingAndReset() throws {
        let registry = AXAuthCardRegistry()
        try registry.register(card(id: "one"))
        registry.clearPending()
        XCTAssertEqual(registry.pendingCount(), 0)
        XCTAssertThrowsError(try registry.consume(
            cardID: "one", intent: .delete, target: "pick_c1-3", now: base
        ))
        try registry.register(card(id: "two"))
        _ = try registry.consume(
            cardID: "two", intent: .delete, target: "pick_c1-3", now: base
        )
        registry.reset()
        XCTAssertNoThrow(try registry.register(card(id: "two")))
    }

    func testDangerousIntentDetector() {
        XCTAssertEqual(AXDangerousIntentDetector.detect(title: "Delete", label: nil), .delete)
        XCTAssertEqual(AXDangerousIntentDetector.detect(title: "Remove Item", label: nil), .delete)
        XCTAssertEqual(AXDangerousIntentDetector.detect(title: "删除", label: nil), .delete)
        XCTAssertEqual(AXDangerousIntentDetector.detect(title: "Consume", label: nil), .consume)
        XCTAssertEqual(AXDangerousIntentDetector.detect(title: "购买", label: nil), .consume)
        XCTAssertNil(AXDangerousIntentDetector.detect(title: "Save", label: "Keep"))
        XCTAssertNil(AXDangerousIntentDetector.detect(title: nil, label: nil))
    }

    func testActDangerousTargetRequiresAndConsumesRegisteredCard() {
        let resolver = MapAXResolver()
        let resolved = AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        resolver.results["Demo App"] = .found(resolved)
        let apps = StubRunningApps()
        apps.resolutions["Demo App"] = .found(resolved)
        let tree = AXNode(
            identity: 1, role: "AXWindow", title: "Main",
            frame: AXFrame(x: 0, y: 0, width: 600, height: 400),
            children: [AXNode(
                identity: 2, role: "AXButton", title: "Delete",
                frame: AXFrame(x: 10, y: 10, width: 60, height: 24)
            )]
        )
        let authCards = AXAuthCardRegistry()
        let service = AXQueryService(
            resolver: resolver,
            reader: StubAXReader(.success(AXReadResult(
                root: tree, windowTitle: "Main",
                windowFrame: AXFrame(x: 0, y: 0, width: 600, height: 400)
            ))),
            directoryBackend: FakeAXDirectoryBackend(),
            localPathProbe: StubLocalPathProbe(),
            authCards: authCards
        )
        let axLive = FakeAXLiveBackend()
        let windowElement = makeElement(
            role: "AXWindow", title: "Main",
            frame: AXFrame(x: 0, y: 0, width: 600, height: 400)
        )
        let deleteElement = makeElement(
            role: "AXButton", title: "Delete",
            frame: AXFrame(x: 10, y: 10, width: 60, height: 24)
        )
        axLive.elementsToReturn = [windowElement, deleteElement]
        axLive.actionsByElement[FakeAXLiveBackend.key(deleteElement)] = ["AXPress"]
        var session = opTestSession(
            apps: apps, axLive: axLive, axService: service
        )
        let capture = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":1,"op":"ax","app":"Demo App"}"#
        ))!)
        let captureID = capture["capture_id"] as? String ?? ""
        let elements = capture["elements"] as? [[String: Any]] ?? []
        let deleteElementJSON = elements.first { ($0["title"] as? String) == "Delete" } ?? [:]
        let index = deleteElementJSON["n"] as? Int ?? 0
        XCTAssertEqual(index, 2)
        let actLine = #"{"id":2,"op":"act","app":"Demo App","index":\#(index),"action":"press"}"#
        let denied = jsonObject(outcomeReply(handleLine(&session, actLine))!)
        XCTAssertEqual(denied["code"] as? String, "denied")
        XCTAssertTrue((denied["error"] as? String)?.contains("auth_card_required") == true)
        XCTAssertTrue(axLive.performCalls.isEmpty)

        let target = "\(captureID):\(index)"
        let card = AXAuthorizationCard(
            cardID: "act-card-1", intent: .delete, target: target,
            finalTranscript: "Delete it.", microphoneEvidence: "mic-1",
            sentenceEnding: true, isFinal: true,
            createdAt: Date(), expiresAt: Date().addingTimeInterval(60)
        )
        XCTAssertNoThrow(try session.registerAuthorizationCard(card))
        let allowed = jsonObject(outcomeReply(handleLine(
            &session,
            #"{"id":3,"op":"act","app":"Demo App","index":\#(index),"action":"press","auth_card_id":"act-card-1"}"#
        ))!)
        XCTAssertTrue(isJSONBool(allowed["ok"], true))
        XCTAssertEqual(allowed["via"] as? String, "ax-press")
        XCTAssertEqual(axLive.performCalls.count, 1)
        let reused = jsonObject(outcomeReply(handleLine(
            &session,
            #"{"id":4,"op":"act","app":"Demo App","index":\#(index),"action":"press","auth_card_id":"act-card-1"}"#
        ))!)
        XCTAssertEqual(reused["code"] as? String, "denied")
        XCTAssertTrue((reused["error"] as? String)?.contains("auth_card_reused") == true)
        XCTAssertEqual(axLive.performCalls.count, 1)
    }
}
