import Foundation
import XCTest
@testable import GoldendiveNativeCore

final class OpenOpsTests: XCTestCase {
    private func reply(_ session: inout HelperSession, _ line: String) -> [String: Any] {
        guard let outcome = handleLine(&session, line),
              let result = outcomeReply(outcome) else {
            XCTFail("expected reply for \(line)")
            return [:]
        }
        return jsonObject(result)
    }

    func testOpenAppSuccessAndResolutionErrors() {
        let apps = StubRunningApps()
        apps.resolutions["Demo App"] = .found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        )
        apps.infos[123] = AppInfo(
            pid: 123, name: "Demo App", bundleID: "com.example.demo",
            path: "/Applications/Demo App.app"
        )
        let backend = StubOpenBackend()
        var session = opTestSession(apps: apps, openBackend: backend)

        let ok = reply(&session, #"{"id":1,"op":"open","target":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(ok["ok"], true))
        XCTAssertTrue(isJSONBool(ok["opened"], true))
        XCTAssertEqual(ok["kind"] as? String, "app")
        XCTAssertEqual(ok["target"] as? String, "Demo App")
        XCTAssertEqual(ok["app"] as? String, "Demo App")
        XCTAssertEqual(ok["pid"] as? Int, 123)
        XCTAssertEqual(ok["bundle_id"] as? String, "com.example.demo")
        XCTAssertEqual(backend.openedApps.count, 1)
        XCTAssertEqual(backend.openedApps[0].path, "/Applications/Demo App.app")
        XCTAssertEqual(backend.openedApps[0].pid, 123)

        let missing = reply(&session, #"{"id":2,"op":"open","target":"Ghost"}"#)
        XCTAssertEqual(missing["code"] as? String, "not_found")

        apps.resolutions["Dup"] = .ambiguous(2)
        let dup = reply(&session, #"{"id":3,"op":"open","target":"Dup"}"#)
        XCTAssertEqual(dup["code"] as? String, "ambiguous")

        apps.resolutions["NoOpen"] = .found(
            AXResolvedApp(pid: 321, name: "NoOpen", bundleID: nil)
        )
        backend.openAppResult = false
        let failed = reply(&session, #"{"id":4,"op":"open","target":"NoOpen"}"#)
        XCTAssertEqual(failed["code"] as? String, "failed")
        XCTAssertEqual(backend.openedApps.count, 2)
    }

    func testOpenExistingFolderFileAndMissingPath() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("gd-open-dir-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let file = dir.appendingPathComponent("note.txt")
        XCTAssertTrue(FileManager.default.createFile(
            atPath: file.path, contents: Data("hi".utf8)
        ))

        let backend = StubOpenBackend()
        var session = opTestSession(openBackend: backend)

        let folder = reply(
            &session, #"{"id":1,"op":"open","target":"\#(dir.path)"}"#
        )
        XCTAssertTrue(isJSONBool(folder["ok"], true))
        XCTAssertTrue(isJSONBool(folder["opened"], true))
        XCTAssertEqual(folder["kind"] as? String, "folder")
        XCTAssertEqual(folder["target"] as? String, dir.path)
        XCTAssertEqual(backend.openedPaths, [dir.path])

        let openedFile = reply(
            &session, #"{"id":2,"op":"open","target":"\#(file.path)"}"#
        )
        XCTAssertTrue(isJSONBool(openedFile["ok"], true))
        XCTAssertEqual(openedFile["kind"] as? String, "file")
        XCTAssertEqual(backend.openedPaths.last, file.path)

        let home = reply(&session, #"{"id":3,"op":"open","target":"~"}"#)
        XCTAssertTrue(isJSONBool(home["ok"], true))
        XCTAssertEqual(home["kind"] as? String, "folder")
        XCTAssertEqual(home["target"] as? String, "~")
        XCTAssertEqual(backend.openedPaths.last, NSHomeDirectory())

        let missingPath = dir.appendingPathComponent("missing").path
        let missing = reply(
            &session, #"{"id":4,"op":"open","target":"\#(missingPath)"}"#
        )
        XCTAssertEqual(missing["code"] as? String, "not_found")
        XCTAssertEqual(backend.openedPaths.count, 3)

        backend.openPathResult = false
        let failed = reply(
            &session, #"{"id":5,"op":"open","target":"\#(dir.path)"}"#
        )
        XCTAssertEqual(failed["code"] as? String, "failed")
    }

    func testOpenWebAndMailtoURLsWithBoundedReadback() {
        let finder = StubOpenBackend.app("com.apple.finder", name: "Finder")
        let safari = StubOpenBackend.app("com.apple.Safari", name: "Safari")
        let backend = StubOpenBackend()
        backend.frontmostSequence = [finder, finder, finder, safari]
        backend.frontmostApp = safari
        var session = opTestSession(openBackend: backend)

        let web = reply(
            &session, #"{"id":1,"op":"open","target":"https://example.org/a"}"#
        )
        XCTAssertTrue(isJSONBool(web["ok"], true))
        XCTAssertTrue(isJSONBool(web["opened"], true))
        XCTAssertEqual(web["kind"] as? String, "url")
        XCTAssertEqual(web["target"] as? String, "https://example.org/a")
        XCTAssertTrue(isJSONBool(web["verified"], true))
        XCTAssertEqual(backend.openedURLs.first, URL(string: "https://example.org/a"))
        XCTAssertEqual(backend.pauseCount, 2)

        let http = reply(
            &session, #"{"id":2,"op":"open","target":"http://example.org/b"}"#
        )
        XCTAssertTrue(isJSONBool(http["ok"], true))
        XCTAssertTrue(isJSONBool(http["verified"], true))
        XCTAssertEqual(backend.openedURLs.count, 2)

        let unverifiedBackend = StubOpenBackend()
        unverifiedBackend.frontmostApp = finder
        var unverifiedSession = opTestSession(openBackend: unverifiedBackend)
        let timedOut = reply(
            &unverifiedSession,
            #"{"id":3,"op":"open","target":"https://example.org/c"}"#
        )
        XCTAssertTrue(isJSONBool(timedOut["ok"], true))
        XCTAssertTrue(isJSONBool(timedOut["verified"], false))
        XCTAssertEqual(unverifiedBackend.pauseCount, OpenOps.readbackPolls - 1)
        XCTAssertEqual(
            unverifiedBackend.pauseTotalMs,
            (OpenOps.readbackPolls - 1) * OpenOps.readbackIntervalMs
        )

        let mailBackend = StubOpenBackend()
        mailBackend.frontmostApp = finder
        var mailSession = opTestSession(openBackend: mailBackend)
        let mail = reply(
            &mailSession,
            #"{"id":4,"op":"open","target":"mailto:me@example.org?subject=Hi%20there"}"#
        )
        XCTAssertTrue(isJSONBool(mail["ok"], true))
        XCTAssertEqual(mail["kind"] as? String, "url")
        XCTAssertTrue(isJSONBool(mail["verified"], false))
        XCTAssertEqual(mailBackend.pauseCount, 0)
        XCTAssertEqual(
            mailBackend.openedURLs,
            [URL(string: "mailto:me@example.org?subject=Hi%20there")]
        )

        let failing = StubOpenBackend()
        failing.openURLResult = false
        var failingSession = opTestSession(openBackend: failing)
        let failed = reply(
            &failingSession, #"{"id":5,"op":"open","target":"https://example.org/d"}"#
        )
        XCTAssertEqual(failed["code"] as? String, "failed")
    }

    func testOpenNonRunningAppByNameBundleIDPathAndErrors() {
        let apps = StubRunningApps()
        let locator = StubAppLocator()
        let backend = StubOpenBackend()
        var session = opTestSession(
            apps: apps, openBackend: backend, appLocator: locator
        )

        locator.results["Safari"] = .found(LocatedApp(
            name: "Safari", bundleID: "com.apple.Safari", path: "/Applications/Safari.app"
        ))
        let byName = reply(&session, #"{"id":1,"op":"open","target":"Safari"}"#)
        XCTAssertTrue(isJSONBool(byName["ok"], true))
        XCTAssertTrue(isJSONBool(byName["opened"], true))
        XCTAssertEqual(byName["kind"] as? String, "app")
        XCTAssertEqual(byName["target"] as? String, "Safari")
        XCTAssertEqual(byName["app"] as? String, "Safari")
        XCTAssertEqual(byName["bundle_id"] as? String, "com.apple.Safari")
        XCTAssertEqual(byName["path"] as? String, "/Applications/Safari.app")
        XCTAssertTrue(isJSONBool(byName["launched"], true))
        XCTAssertEqual(byName["state"] as? String, "launched")
        XCTAssertEqual(backend.launchedApps, ["/Applications/Safari.app"])
        XCTAssertTrue(backend.openedApps.isEmpty)

        locator.results["com.apple.calculator"] = .found(LocatedApp(
            name: "Calculator", bundleID: "com.apple.calculator",
            path: "/System/Applications/Calculator.app"
        ))
        let byBundle = reply(
            &session, #"{"id":2,"op":"open","target":"com.apple.calculator"}"#
        )
        XCTAssertTrue(isJSONBool(byBundle["ok"], true))
        XCTAssertEqual(byBundle["kind"] as? String, "app")
        XCTAssertEqual(byBundle["app"] as? String, "Calculator")
        XCTAssertEqual(byBundle["bundle_id"] as? String, "com.apple.calculator")
        XCTAssertEqual(byBundle["path"] as? String, "/System/Applications/Calculator.app")
        XCTAssertEqual(backend.launchedApps.last, "/System/Applications/Calculator.app")

        locator.results["/System/Applications/Notes.app"] = .found(LocatedApp(
            name: "Notes", bundleID: "com.apple.Notes",
            path: "/System/Applications/Notes.app"
        ))
        let byPath = reply(
            &session, #"{"id":3,"op":"open","target":"/System/Applications/Notes.app"}"#
        )
        XCTAssertTrue(isJSONBool(byPath["ok"], true))
        XCTAssertEqual(byPath["kind"] as? String, "app")
        XCTAssertEqual(byPath["app"] as? String, "Notes")
        XCTAssertEqual(byPath["path"] as? String, "/System/Applications/Notes.app")
        XCTAssertEqual(backend.launchedApps.last, "/System/Applications/Notes.app")
        XCTAssertEqual(backend.openedPaths.count, 0)

        let missing = reply(&session, #"{"id":4,"op":"open","target":"Ghost"}"#)
        XCTAssertEqual(missing["code"] as? String, "not_found")
        XCTAssertEqual(backend.launchedApps.count, 3)

        locator.results["Dup"] = .ambiguous(2)
        let ambiguous = reply(&session, #"{"id":5,"op":"open","target":"Dup"}"#)
        XCTAssertEqual(ambiguous["code"] as? String, "ambiguous")
        XCTAssertEqual(backend.launchedApps.count, 3)

        locator.results["Loose"] = .found(LocatedApp(
            name: "Loose", bundleID: nil, path: "/Applications/Loose.app"
        ))
        let noBundle = reply(&session, #"{"id":6,"op":"open","target":"Loose"}"#)
        XCTAssertTrue(isJSONBool(noBundle["ok"], true))
        XCTAssertNil(noBundle["bundle_id"])
        XCTAssertEqual(noBundle["path"] as? String, "/Applications/Loose.app")

        locator.results["Broken"] = .found(LocatedApp(
            name: "Broken", bundleID: "com.example.broken", path: "/Applications/Broken.app"
        ))
        backend.launchAppResult = false
        let failed = reply(&session, #"{"id":7,"op":"open","target":"Broken"}"#)
        XCTAssertEqual(failed["code"] as? String, "failed")
        XCTAssertEqual(backend.launchedApps.last, "/Applications/Broken.app")
    }

    func testOpenRunningAppStillTakesPrecedenceOverLocator() {
        let apps = StubRunningApps()
        apps.resolutions["Demo App"] = .found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        )
        let locator = StubAppLocator()
        let backend = StubOpenBackend()
        var session = opTestSession(
            apps: apps, openBackend: backend, appLocator: locator
        )

        let ok = reply(&session, #"{"id":1,"op":"open","target":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(ok["ok"], true))
        XCTAssertEqual(ok["pid"] as? Int, 123)
        XCTAssertEqual(backend.openedApps.count, 1)
        XCTAssertTrue(backend.launchedApps.isEmpty)
        XCTAssertTrue(locator.queries.isEmpty)
    }
}
