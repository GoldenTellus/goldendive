import XCTest
@testable import GoldendiveNativeCore

final class AXDirectoryTests: XCTestCase {
    private func documentsWindow() -> AXDirectoryWindowSnapshot {
        localWindow(rows: [
            AXDirectoryRawRow(
                name: "Projects", kind: "folder",
                frame: AXFrame(x: 10, y: 10, width: 100, height: 20)
            ),
            AXDirectoryRawRow(
                name: "notes.txt", kind: "file",
                frame: AXFrame(x: 10, y: 40, width: 100, height: 20)
            ),
            AXDirectoryRawRow(name: "Secret", kind: "folder", secure: true),
            AXDirectoryRawRow(
                name: "Archive", kind: "folder",
                frame: AXFrame(x: 10, y: 70, width: 100, height: 20)
            ),
            AXDirectoryRawRow(
                name: "Photos", kind: "folder",
                frame: AXFrame(x: 10, y: 100, width: 100, height: 20)
            )
        ])
    }

    private func tokenMatches(_ token: String, prefix: String) -> Bool {
        token.hasPrefix(prefix)
            && token.range(of: "^\(prefix)[a-zA-Z0-9-]{1,60}$", options: .regularExpression) != nil
    }

    func testDirectoryRowsTokensAndSecureExclusion() {
        let window = documentsWindow()
        let probe = localProbe(for: window)
        var (session, _, _, _, _, _) = directoryFixture(windows: [window], probe: probe)
        let reply = dirReply(&session, #"{"id":1,"op":"ax.directory","app":"Finder"}"#)
        XCTAssertTrue(isJSONBool(reply["ok"], true))
        XCTAssertEqual(reply["scope"] as? String, "general")
        XCTAssertEqual(reply["app"] as? String, "Finder")
        XCTAssertEqual(reply["pid"] as? Int, 500)
        XCTAssertEqual(reply["window_id"] as? Int, 7)
        XCTAssertEqual(reply["window_title"] as? String, "Documents")
        XCTAssertEqual(reply["path"] as? String, "/Users/demo/Documents")
        XCTAssertEqual(reply["capture_id"] as? String, "d1")
        XCTAssertEqual(reply["table"] as? String, "td1")
        XCTAssertTrue(isJSONBool(reply["local_only"], false))
        let dirToken = reply["directory_token"] as? String ?? ""
        XCTAssertTrue(tokenMatches(dirToken, prefix: "dir_"))

        let rows = reply["rows"] as? [[String: Any]] ?? []
        XCTAssertEqual(rows.count, 4)
        XCTAssertEqual(rows.compactMap { $0["name"] as? String }, [
            "Projects", "notes.txt", "Archive", "Photos"
        ])
        XCTAssertFalse(rows.contains { ($0["name"] as? String) == "Secret" })
        XCTAssertFalse(rows.contains { $0["value"] != nil })
        XCTAssertEqual(rows.map { $0["n"] as? Int }, [1, 2, 3, 4])
        XCTAssertEqual(rows[0]["kind"] as? String, "folder")
        XCTAssertEqual(rows[1]["kind"] as? String, "file")
        let tokens = rows.compactMap { $0["token"] as? String }
        XCTAssertEqual(Set(tokens).count, 4)
        for token in tokens {
            XCTAssertTrue(tokenMatches(token, prefix: "dir_"), token)
            XCTAssertNotEqual(token, dirToken)
        }
    }

    func testDirectoryLimitDefaultsAndValidation() {
        let window = documentsWindow()
        var (session, _, _, _, _, _) = directoryFixture(
            windows: [window], probe: localProbe(for: window)
        )
        let limited = dirReply(
            &session, #"{"id":1,"op":"ax.directory","app":"Finder","limit":1}"#
        )
        XCTAssertEqual(limited["count"] as? Int, 1)
        XCTAssertEqual(limited["total"] as? Int, 4)
        XCTAssertTrue(isJSONBool(limited["truncated"], true))
        XCTAssertEqual((limited["rows"] as? [[String: Any]])?.first?["name"] as? String, "Projects")

        let defaultApp = dirReply(&session, #"{"id":2,"op":"ax.directory"}"#)
        XCTAssertTrue(isJSONBool(defaultApp["ok"], true))
        XCTAssertEqual(defaultApp["app"] as? String, "Finder")
        XCTAssertEqual(defaultApp["capture_id"] as? String, "d2")

        let badLimit = dirReply(
            &session, #"{"id":3,"op":"ax.directory","app":"Finder","limit":0}"#
        )
        XCTAssertEqual(badLimit["code"] as? String, "invalid_args")
        let direction = dirReply(
            &session, #"{"id":4,"op":"ax.directory","app":"Finder","direction":"left"}"#
        )
        XCTAssertEqual(direction["code"] as? String, "invalid_args")
        let ghost = dirReply(
            &session, #"{"id":5,"op":"ax.directory","app":"Ghost"}"#
        )
        XCTAssertEqual(ghost["code"] as? String, "not_found")
        let badType = dirReply(
            &session, #"{"id":6,"op":"ax.directory","app":42}"#
        )
        XCTAssertEqual(badType["code"] as? String, "invalid_args")

        let many = localWindow(rows: (1...85).map {
            AXDirectoryRawRow(name: "Row\($0)", kind: "folder")
        })
        var (boundedSession, _, _, _, _, _) = directoryFixture(
            windows: [many], probe: localProbe(for: many)
        )
        let bounded = dirReply(&boundedSession, #"{"id":1,"op":"ax.directory","app":"Finder"}"#)
        XCTAssertTrue(isJSONBool(bounded["ok"], true))
        XCTAssertEqual(bounded["count"] as? Int, 80)
        XCTAssertEqual(bounded["total"] as? Int, 80)
        XCTAssertTrue(isJSONBool(bounded["truncated"], true))
    }

    func testDirectoryPermissionAndRowPathRejectionFailClosed() {
        let window = documentsWindow()
        var (denied, _, _, _, _, _) = directoryFixture(
            windows: [window], probe: localProbe(for: window), accessibility: false
        )
        let permission = dirReply(&denied, #"{"id":1,"op":"ax.directory","app":"Finder"}"#)
        XCTAssertEqual(permission["code"] as? String, "permission")

        let badName = localWindow(rows: [AXDirectoryRawRow(name: "../evil", kind: "folder")])
        var (session1, _, _, _, _, _) = directoryFixture(
            windows: [badName], probe: localProbe(for: badName)
        )
        let badNameReply = dirReply(&session1, #"{"id":1,"op":"ax.directory","app":"Finder"}"#)
        XCTAssertEqual(badNameReply["code"] as? String, "invalid_args")

        let escaping = localWindow(rows: [
            AXDirectoryRawRow(name: "File", kind: "file", path: "/Users/demo/Other/File")
        ])
        var (session2, _, _, _, _, _) = directoryFixture(
            windows: [escaping], probe: localProbe(for: escaping)
        )
        let escapeReply = dirReply(&session2, #"{"id":1,"op":"ax.directory","app":"Finder"}"#)
        XCTAssertEqual(escapeReply["code"] as? String, "invalid_args")

        let controlName = localWindow(rows: [
            AXDirectoryRawRow(name: "Bad\u{01}Name", kind: "folder")
        ])
        var (session3, _, _, _, _, _) = directoryFixture(
            windows: [controlName], probe: localProbe(for: controlName)
        )
        let controlReply = dirReply(&session3, #"{"id":1,"op":"ax.directory","app":"Finder"}"#)
        XCTAssertEqual(controlReply["code"] as? String, "invalid_args")
    }

}
