import XCTest
@testable import GoldendiveNativeCore

final class AXDirectoryWindowTests: XCTestCase {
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
    func testWindowFilterDirectionAppAndWindowId() {
        let w1 = localWindow(id: 1, title: "Left", frame: AXFrame(x: 0, y: 0, width: 400, height: 400), rows: [
            AXDirectoryRawRow(name: "LeftA", kind: "folder", frame: AXFrame(x: 10, y: 10, width: 50, height: 20))
        ])
        let w2 = localWindow(id: 2, title: "Right", frame: AXFrame(x: 500, y: 0, width: 400, height: 600), rows: [
            AXDirectoryRawRow(name: "Alpha", kind: "folder", frame: AXFrame(x: 510, y: 10, width: 50, height: 20)),
            AXDirectoryRawRow(name: "Beta", kind: "folder", frame: AXFrame(x: 800, y: 500, width: 50, height: 20)),
            AXDirectoryRawRow(name: "NoFrame", kind: "folder")
        ])
        let safariWindow = localWindow(id: 9, title: "Downloads", path: "/Users/demo/Downloads", rows: [
            AXDirectoryRawRow(name: "File", kind: "file", frame: AXFrame(x: 0, y: 0, width: 20, height: 20))
        ])
        let probe = StubLocalPathProbe()
        let (session0, _, backend, _, _, resolver) = directoryFixture(
            windows: [w1, w2], probe: probe
        )
        var session = session0
        backend.windowsForPID[600] = [safariWindow]
        resolver.results["Safari"] = .found(
            AXResolvedApp(pid: 600, name: "Safari", bundleID: "com.apple.Safari")
        )

        let left = dirReply(
            &session,
            #"{"id":1,"op":"ax.directory.window","app":"Finder","window_id":2,"direction":"left"}"#
        )
        XCTAssertTrue(isJSONBool(left["ok"], true))
        XCTAssertEqual(left["scope"] as? String, "window")
        XCTAssertEqual(left["window_id"] as? Int, 2)
        XCTAssertEqual(left["direction"] as? String, "left")
        XCTAssertEqual((left["rows"] as? [[String: Any]] ?? []).compactMap { $0["name"] as? String }, ["Alpha"])

        let right = dirReply(
            &session,
            #"{"id":2,"op":"ax.directory.window","app":"Finder","window_title":"Right","direction":"right"}"#
        )
        XCTAssertEqual((right["rows"] as? [[String: Any]] ?? []).compactMap { $0["name"] as? String }, ["Beta"])

        let top = dirReply(
            &session,
            #"{"id":3,"op":"ax.directory.window","app":"Finder","window_id":2,"direction":"top"}"#
        )
        XCTAssertEqual((top["rows"] as? [[String: Any]] ?? []).compactMap { $0["name"] as? String }, ["Alpha"])

        let named = dirReply(
            &session,
            #"{"id":4,"op":"ax.directory.window","app":"Finder","window_id":2,"names":["Beta","Alpha"]}"#
        )
        XCTAssertEqual(Set((named["rows"] as? [[String: Any]] ?? []).compactMap { $0["name"] as? String }), ["Alpha", "Beta"])

        let safari = dirReply(
            &session,
            #"{"id":5,"op":"ax.directory.window","app":"Safari","window_id":9}"#
        )
        XCTAssertTrue(isJSONBool(safari["ok"], true))
        XCTAssertEqual(safari["app"] as? String, "Safari")
        XCTAssertEqual(safari["pid"] as? Int, 600)
        XCTAssertEqual(safari["window_title"] as? String, "Downloads")

        let missing = dirReply(
            &session, #"{"id":6,"op":"ax.directory.window","app":"Finder","window_id":99}"#
        )
        XCTAssertEqual(missing["code"] as? String, "not_found")
        let badDirection = dirReply(
            &session,
            #"{"id":7,"op":"ax.directory.window","app":"Finder","direction":"diagonal"}"#
        )
        XCTAssertEqual(badDirection["code"] as? String, "invalid_args")
        let tooManyNames = dirReply(
            &session,
            #"{"id":8,"op":"ax.directory.window","app":"Finder","names":["a","b","c","d"]}"#
        )
        XCTAssertEqual(tooManyNames["code"] as? String, "invalid_args")
        let bothNames = dirReply(
            &session,
            #"{"id":9,"op":"ax.directory.window","app":"Finder","name":"Alpha","names":["Alpha"]}"#
        )
        XCTAssertEqual(bothNames["code"] as? String, "invalid_args")
    }
}
