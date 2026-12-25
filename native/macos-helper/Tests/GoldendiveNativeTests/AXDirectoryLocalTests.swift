import XCTest
@testable import GoldendiveNativeCore

final class AXDirectoryLocalTests: XCTestCase {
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
    func testLocalTokensAndDirectoryChangeFailClosed() {
        let window = documentsWindow()
        let probe = localProbe(for: window)
        let clock = FakeClock()
        var (session, _, backend, _, _, _) = directoryFixture(
            windows: [window], probe: probe, clock: clock
        )
        let query = dirReply(
            &session, #"{"id":1,"op":"ax.directory.local","app":"Finder"}"#
        )
        XCTAssertTrue(isJSONBool(query["ok"], true))
        XCTAssertEqual(query["scope"] as? String, "local")
        XCTAssertTrue(isJSONBool(query["local_only"], true))
        XCTAssertEqual(query["path_scope"] as? String, "local")
        let dirToken = query["directory_token"] as? String ?? ""
        XCTAssertTrue(tokenMatches(dirToken, prefix: "dir_local-"))
        let rows = query["rows"] as? [[String: Any]] ?? []
        let projectsToken = rows.first { ($0["name"] as? String) == "Projects" }?["token"] as? String
        XCTAssertNotNil(projectsToken)
        XCTAssertTrue(tokenMatches(projectsToken ?? "", prefix: "dir_local-"))

        let line = #"{"id":2,"op":"open_folder","token":"\#(projectsToken ?? "")","gesture":"open"}"#
        let opened = dirReply(&session, line)
        XCTAssertTrue(isJSONBool(opened["ok"], true))
        XCTAssertTrue(isJSONBool(opened["opened"], true))
        XCTAssertEqual(opened["via"] as? String, "ax-menu")
        XCTAssertEqual(opened["directory_status"] as? String, "opened")
        XCTAssertEqual(opened["effect"] as? String, "unverifiable")
        XCTAssertTrue(isJSONBool(opened["observed"], true))
        XCTAssertTrue(isJSONBool(opened["replay"], false))
        XCTAssertEqual(opened["gesture"] as? String, "open")
        XCTAssertEqual(opened["route"] as? String, "background")
        XCTAssertEqual(backend.openFolderCalls.count, 1)
        XCTAssertEqual(backend.openFolderCalls[0].gesture, .open)
        XCTAssertEqual(backend.openFolderCalls[0].pid, 500)
        XCTAssertTrue(backend.activateCalls.isEmpty)

        // Replay with the same token is refused and never calls the backend again.
        let replay = dirReply(&session, line)
        XCTAssertEqual(replay["code"] as? String, "stale")
        XCTAssertEqual(backend.openFolderCalls.count, 1)

        // A fresh token fails closed when the directory contents change.
        let query2 = dirReply(
            &session, #"{"id":3,"op":"ax.directory.local","app":"Finder"}"#
        )
        let rows2 = query2["rows"] as? [[String: Any]] ?? []
        let token2 = rows2.first?["token"] as? String ?? ""
        backend.defaultWindows = [localWindow(rows: [
            AXDirectoryRawRow(name: "Projects", kind: "folder"),
            AXDirectoryRawRow(name: "NewFolder", kind: "folder")
        ])]
        let changed = dirReply(
            &session, #"{"id":4,"op":"open_folder","token":"\#(token2)","gesture":"open"}"#
        )
        XCTAssertEqual(changed["code"] as? String, "stale")
        XCTAssertEqual(backend.openFolderCalls.count, 1)
    }

    func testLocalTokenExpiryAndNonLocalRejection() {
        let window = documentsWindow()
        let clock = FakeClock()
        var (session, _, backend, _, _, _) = directoryFixture(
            windows: [window], probe: localProbe(for: window), clock: clock, ttl: 45
        )
        let query = dirReply(&session, #"{"id":1,"op":"ax.directory.local","app":"Finder"}"#)
        let token = (query["rows"] as? [[String: Any]])?.first?["token"] as? String ?? ""
        clock.advance(46)
        let expired = dirReply(
            &session, #"{"id":2,"op":"open_folder","token":"\#(token)","gesture":"open"}"#
        )
        XCTAssertEqual(expired["code"] as? String, "stale")
        XCTAssertTrue(backend.openFolderCalls.isEmpty)

        let scopes: [AXDirectoryPathScope] = [.icloud, .cloud, .network, .drive]
        for scope in scopes {
            let path = "/Users/demo/\(scope.rawValue)/Docs"
            let remote = localWindow(title: scope.rawValue, path: path, rows: [])
            let probe = StubLocalPathProbe()
            probe.setScope(path, scope)
            var (remoteSession, _, remoteBackend, _, _, _) = directoryFixture(
                windows: [remote], probe: probe
            )
            let reply = dirReply(
                &remoteSession, #"{"id":1,"op":"ax.directory.local","app":"Finder"}"#
            )
            XCTAssertEqual(reply["code"] as? String, "denied", scope.rawValue)
            XCTAssertTrue(
                (reply["error"] as? String)?.contains("directory_not_local") == true,
                "\(scope.rawValue): \(reply)"
            )
            XCTAssertTrue(remoteBackend.openFolderCalls.isEmpty)
        }
    }

    func testLocalNonFinderTraversalAndControlRejection() {
        let window = documentsWindow()
        var (session, _, _, _, _, resolver) = directoryFixture(
            windows: [window], probe: localProbe(for: window)
        )
        resolver.results["Safari"] = .found(
            AXResolvedApp(pid: 600, name: "Safari", bundleID: "com.apple.Safari")
        )
        let nonFinder = dirReply(
            &session, #"{"id":1,"op":"ax.directory.local","app":"Safari"}"#
        )
        XCTAssertEqual(nonFinder["code"] as? String, "denied")
        XCTAssertTrue((nonFinder["error"] as? String)?.contains("directory_local_requires_finder") == true)

        var traversal = window
        traversal = localWindow(path: "/Users/demo/Documents/../Other", rows: [])
        var (session2, _, _, _, _, _) = directoryFixture(
            windows: [traversal], probe: localProbe(for: traversal)
        )
        let traversalReply = dirReply(&session2, #"{"id":1,"op":"ax.directory.local","app":"Finder"}"#)
        XCTAssertEqual(traversalReply["code"] as? String, "invalid_args")

        let controlPath = localWindow(path: "/Users/demo/Doc\u{01}", rows: [])
        var (session3, _, _, _, _, _) = directoryFixture(
            windows: [controlPath], probe: localProbe(for: controlPath)
        )
        let controlReply = dirReply(&session3, #"{"id":1,"op":"ax.directory.local","app":"Finder"}"#)
        XCTAssertEqual(controlReply["code"] as? String, "invalid_args")

        let relative = localWindow(path: "Documents", rows: [])
        var (session4, _, _, _, _, _) = directoryFixture(
            windows: [relative], probe: localProbe(for: relative)
        )
        let relativeReply = dirReply(&session4, #"{"id":1,"op":"ax.directory.local","app":"Finder"}"#)
        XCTAssertEqual(relativeReply["code"] as? String, "invalid_args")
    }


    func testResetClearsDirectoryTokensAndPendingCards() {
        let window = documentsWindow()
        var (session, _, backend, _, authCards, _) = directoryFixture(
            windows: [window], probe: localProbe(for: window)
        )
        let card = AXAuthorizationCard(
            cardID: "reset-card", intent: .delete, target: "pick_c1-2",
            finalTranscript: "Delete it.", microphoneEvidence: "mic-1",
            sentenceEnding: true, isFinal: true,
            createdAt: Date(), expiresAt: Date().addingTimeInterval(60)
        )
        XCTAssertNoThrow(try session.registerAuthorizationCard(card))
        XCTAssertEqual(authCards.pendingCount(), 1)
        let query = dirReply(&session, #"{"id":1,"op":"ax.directory.local","app":"Finder"}"#)
        let token = (query["rows"] as? [[String: Any]])?.first?["token"] as? String ?? ""
        let reset = dirReply(&session, #"{"id":2,"op":"reset"}"#)
        XCTAssertTrue(isJSONBool(reset["ok"], true))
        XCTAssertEqual(authCards.pendingCount(), 0)
        let opened = dirReply(
            &session, #"{"id":3,"op":"open_folder","token":"\#(token)","gesture":"open"}"#
        )
        XCTAssertEqual(opened["code"] as? String, "stale")
        XCTAssertTrue(backend.openFolderCalls.isEmpty)
    }
}
