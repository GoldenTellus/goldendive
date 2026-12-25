import CoreGraphics
import Foundation
import XCTest
@testable import GoldendiveNativeCore

final class AppCaptureOpsTests: XCTestCase {
    private func makeFixture(
        accessibility: Bool = true,
        screenRecording: Bool = true,
        withWindow: Bool = true
    ) -> (
        session: HelperSession, apps: StubRunningApps, windows: StubWindowListing,
        terminator: StubAppTerminator, displays: StubDisplayCatalog,
        captureBackend: FakeCaptureBackend, probe: StubSessionProbe
    ) {
        let apps = StubRunningApps()
        apps.resolutions["Demo App"] = .found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        )
        apps.infos[123] = AppInfo(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        let windows = StubWindowListing()
        if withWindow {
            windows.all = [WindowInfo(
                id: 77, pid: 123, app: "Demo App", title: "Main",
                frame: CGRect(x: 100, y: 200, width: 400, height: 300),
                displayID: 1, scale: 2
            )]
        }
        let terminator = StubAppTerminator()
        let displays = StubDisplayCatalog()
        displays.all = [
            StubDisplayCatalog.display(
                id: 1, bounds: CGRect(x: 0, y: 0, width: 1000, height: 500),
                scale: 2, main: true, name: "Main Display"
            ),
            StubDisplayCatalog.display(
                id: 2, bounds: CGRect(x: 1000, y: 0, width: 800, height: 600),
                scale: 1, rotation: 90, mirrorOf: 1, name: "Side"
            )
        ]
        let captureBackend = FakeCaptureBackend()
        let probe = StubSessionProbe()
        let session = opTestSession(
            apps: apps, windows: windows, terminator: terminator,
            captureBackend: captureBackend, displays: displays, sessionProbe: probe,
            accessibility: accessibility, screenRecording: screenRecording
        )
        return (session, apps, windows, terminator, displays, captureBackend, probe)
    }

    private func reply(_ session: inout HelperSession, _ line: String) -> [String: Any] {
        jsonObject(outcomeReply(handleLine(&session, line))!)
    }

    func testPidFrontmostTargetAndErrors() {
        var fixture = makeFixture()
        fixture.apps.frontmostApp = AppInfo(pid: 500, name: "Safari", bundleID: "com.apple.Safari")
        let front = reply(&fixture.session, #"{"id":1,"op":"pid"}"#)
        XCTAssertTrue(isJSONBool(front["ok"], true))
        XCTAssertEqual(front["pid"] as? Int, 500)
        XCTAssertEqual(front["app"] as? String, "Safari")
        XCTAssertEqual(front["bundle_id"] as? String, "com.apple.Safari")
        XCTAssertTrue(isJSONBool(front["frontmost"], true))

        let target = reply(&fixture.session, #"{"id":2,"op":"pid","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(target["ok"], true))
        XCTAssertEqual(target["pid"] as? Int, 123)
        XCTAssertFalse(isJSONBool(target["frontmost"], true))

        let missing = reply(&fixture.session, #"{"id":3,"op":"pid","app":"Ghost"}"#)
        XCTAssertEqual(missing["code"] as? String, "not_found")
        let bad = reply(&fixture.session, #"{"id":4,"op":"pid","app":42}"#)
        XCTAssertEqual(bad["code"] as? String, "invalid_args")

        fixture.apps.frontmostApp = nil
        let none = reply(&fixture.session, #"{"id":5,"op":"pid"}"#)
        XCTAssertEqual(none["code"] as? String, "failed")
    }

    func testWindowsAndWindowListing() {
        var fixture = makeFixture()
        fixture.windows.all = [
            WindowInfo(
                id: 10, pid: 123, app: "Demo App", title: "Main",
                frame: CGRect(x: 10, y: 20, width: 100, height: 200),
                displayID: 1, scale: 2
            ),
            WindowInfo(
                id: 11, pid: 123, app: "Demo App", title: "Tiny",
                frame: CGRect(x: 0, y: 0, width: 20, height: 20), scale: 2
            ),
            WindowInfo(
                id: 12, pid: 999, app: "Other", title: "Offscreen",
                frame: CGRect(x: 0, y: 0, width: 300, height: 300),
                onscreen: false, scale: 1
            ),
            WindowInfo(
                id: 13, pid: 123, app: "Demo App", title: "Panel",
                frame: CGRect(x: 0, y: 0, width: 300, height: 300), layer: 5, scale: 2
            )
        ]
        let defaultList = reply(&fixture.session, #"{"id":1,"op":"windows"}"#)
        XCTAssertTrue(isJSONBool(defaultList["ok"], true))
        XCTAssertEqual(defaultList["count"] as? Int, 1)
        let first = (defaultList["windows"] as? [[String: Any]])?.first
        XCTAssertEqual(first?["id"] as? Int, 10)
        XCTAssertEqual(first?["windowId"] as? Int, 10)
        XCTAssertEqual(first?["title"] as? String, "Main")
        XCTAssertEqual(first?["x"] as? Double, 10)
        XCTAssertEqual(first?["scale"] as? Double, 2)
        XCTAssertEqual(first?["display_id"] as? Int, 1)

        let all = reply(&fixture.session, #"{"id":2,"op":"windows","all":true}"#)
        XCTAssertEqual(all["count"] as? Int, 3)

        let filtered = reply(&fixture.session, #"{"id":3,"op":"windows","app":"Demo App","onscreen":false}"#)
        XCTAssertEqual(filtered["count"] as? Int, 1)

        let offscreen = reply(
            &fixture.session, #"{"id":4,"op":"windows","onscreen":false,"all":true}"#
        )
        XCTAssertEqual(offscreen["count"] as? Int, 4)

        let main = reply(&fixture.session, #"{"id":5,"op":"window","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(main["ok"], true))
        XCTAssertEqual(main["windowId"] as? Int, 10)
        XCTAssertEqual(main["width"] as? Double, 100)

        let explicit = reply(&fixture.session, #"{"id":6,"op":"window","window":13}"#)
        XCTAssertTrue(isJSONBool(explicit["ok"], true))
        XCTAssertEqual(explicit["title"] as? String, "Panel")

        let gone = reply(&fixture.session, #"{"id":7,"op":"window","window":999}"#)
        XCTAssertEqual(gone["code"] as? String, "not_found")
        let badID = reply(&fixture.session, #"{"id":8,"op":"window","window":"x"}"#)
        XCTAssertEqual(badID["code"] as? String, "invalid_args")
        let otherOwner = reply(
            &fixture.session, #"{"id":9,"op":"window","app":"Demo App","window":12}"#
        )
        XCTAssertEqual(otherOwner["code"] as? String, "not_found")
        fixture.windows.all = []
        let noWindow = reply(&fixture.session, #"{"id":10,"op":"window","app":"Demo App"}"#)
        XCTAssertEqual(noWindow["code"] as? String, "not_found")
    }

    func testQuitStatesProtectedAppsAndValidation() {
        var fixture = makeFixture()
        fixture.terminator.running = [123]
        let quit = reply(&fixture.session, #"{"id":1,"op":"quit","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(quit["ok"], true))
        XCTAssertEqual(quit["state"] as? String, "quit")
        XCTAssertEqual(quit["pid"] as? Int, 123)
        XCTAssertEqual(fixture.terminator.terminateCalls, [123])

        let notRunning = reply(&fixture.session, #"{"id":2,"op":"quit","app":"Ghost"}"#)
        XCTAssertTrue(isJSONBool(notRunning["ok"], true))
        XCTAssertEqual(notRunning["state"] as? String, "not-running")

        fixture.apps.resolutions["Finder"] = .found(
            AXResolvedApp(pid: 200, name: "Finder", bundleID: "com.apple.finder")
        )
        fixture.terminator.running.insert(200)
        let protected = reply(&fixture.session, #"{"id":3,"op":"quit","app":"Finder"}"#)
        XCTAssertEqual(protected["code"] as? String, "denied")
        XCTAssertFalse(fixture.terminator.terminateCalls.contains(200))

        fixture.apps.resolutions["Self"] = .found(
            AXResolvedApp(pid: 4242, name: "Self", bundleID: "com.example.self")
        )
        fixture.terminator.running.insert(4242)
        let selfQuit = reply(&fixture.session, #"{"id":4,"op":"quit","app":"Self"}"#)
        XCTAssertEqual(selfQuit["code"] as? String, "denied")

        fixture.terminator.running.insert(123)
        fixture.terminator.terminateRemoves = false
        let stuck = reply(
            &fixture.session, #"{"id":5,"op":"quit","app":"Demo App","timeout_ms":500}"#
        )
        XCTAssertTrue(isJSONBool(stuck["ok"], true))
        XCTAssertEqual(stuck["state"] as? String, "running")
        XCTAssertGreaterThan(fixture.terminator.pauseCount, 0)

        fixture.terminator.acceptsTerminate = false
        let refused = reply(&fixture.session, #"{"id":6,"op":"quit","app":"Demo App"}"#)
        XCTAssertEqual(refused["code"] as? String, "failed")

        fixture.terminator.acceptsTerminate = true
        let badTimeout = reply(
            &fixture.session, #"{"id":7,"op":"quit","app":"Demo App","timeout_ms":"soon"}"#
        )
        XCTAssertEqual(badTimeout["code"] as? String, "invalid_args")
        let noApp = reply(&fixture.session, #"{"id":8,"op":"quit"}"#)
        XCTAssertEqual(noApp["code"] as? String, "invalid_args")
    }

    func testFrameHashOptionsOCRAndPath() throws {
        var fixture = makeFixture()
        fixture.captureBackend.ocrLines = [OCRLine(
            text: "hello", x: 1, y: 2, width: 3, height: 4, confidence: 0.9
        )]
        let frame = reply(
            &fixture.session,
            #"{"id":1,"op":"frame","app":"Demo App","max_width":500,"ocr":true}"#
        )
        XCTAssertTrue(isJSONBool(frame["ok"], true))
        XCTAssertEqual(frame["format"] as? String, "png")
        XCTAssertEqual(frame["mime"] as? String, "image/png")
        XCTAssertEqual(frame["width"] as? Int, 500)
        XCTAssertEqual(frame["height"] as? Int, 375)
        XCTAssertEqual(frame["scale"] as? Double, 1.25)
        XCTAssertEqual(frame["window"] as? Int, 77)
        XCTAssertEqual(frame["windowId"] as? Int, 77)
        XCTAssertEqual(frame["origin"] as? [Double], [100, 200])
        XCTAssertEqual(frame["app"] as? String, "Demo App")
        XCTAssertEqual(frame["pid"] as? Int, 123)
        XCTAssertEqual(frame["display_id"] as? Int, 1)
        let firstPNG = try XCTUnwrap(fixture.captureBackend.lastEncodedPNG)
        XCTAssertEqual(frame["hash"] as? String, FNV1a.hex(firstPNG))
        XCTAssertEqual(
            frame["png"] as? String,
            firstPNG.base64EncodedString()
        )
        let text = frame["text"] as? [[String: Any]]
        XCTAssertEqual(text?.first?["text"] as? String, "hello")
        XCTAssertEqual((text?.first?["confidence"] as? NSNumber)?.doubleValue, 0.9)
        XCTAssertEqual(fixture.captureBackend.windowCalls.first?.options.maxWidth, 500)
        XCTAssertEqual(fixture.captureBackend.windowCalls.first?.options.ocr, true)
        XCTAssertEqual(fixture.captureBackend.windowCalls.first?.windowID, 77)

        let jpeg = reply(
            &fixture.session,
            #"{"id":2,"op":"frame","app":"Demo App","format":"jpeg","quality":0.5,"max_width":200}"#
        )
        XCTAssertTrue(isJSONBool(jpeg["ok"], true))
        XCTAssertEqual(jpeg["format"] as? String, "jpeg")
        XCTAssertNil(jpeg["png"])
        XCTAssertNotNil(jpeg["jpeg"] as? String)
        XCTAssertEqual(jpeg["width"] as? Int, 200)
        XCTAssertEqual(jpeg["height"] as? Int, 150)

        let path = FileManager.default.temporaryDirectory
            .appendingPathComponent("gd-frame-\(UUID().uuidString).png").path
        let saved = reply(
            &fixture.session, #"{"id":3,"op":"frame","app":"Demo App","path":"\#(path)"}"#
        )
        XCTAssertTrue(isJSONBool(saved["ok"], true))
        XCTAssertEqual(saved["path"] as? String, path)
        XCTAssertNil(saved["png"])
        XCTAssertEqual(
            try Data(contentsOf: URL(fileURLWithPath: path)),
            try XCTUnwrap(fixture.captureBackend.lastEncodedPNG)
        )
        try? FileManager.default.removeItem(atPath: path)

        let stream = reply(&fixture.session, #"{"id":4,"op":"frame","app":"Demo App","stream":true}"#)
        XCTAssertEqual(stream["code"] as? String, "unsupported")
        let badStream = reply(&fixture.session, #"{"id":5,"op":"frame","app":"Demo App","stream":"yes"}"#)
        XCTAssertEqual(badStream["code"] as? String, "invalid_args")
        let missingApp = reply(&fixture.session, #"{"id":6,"op":"frame"}"#)
        XCTAssertEqual(missingApp["code"] as? String, "invalid_args")
        let missingWindow = reply(&fixture.session, #"{"id":7,"op":"frame","app":"Demo App","window":999}"#)
        XCTAssertEqual(missingWindow["code"] as? String, "not_found")

        let hash = reply(&fixture.session, #"{"id":8,"op":"hash","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(hash["ok"], true))
        XCTAssertEqual(
            hash["hash"] as? String,
            FNV1a.hex(try XCTUnwrap(fixture.captureBackend.lastEncodedPNG))
        )
        XCTAssertEqual(hash["window"] as? Int, 77)
        let hashMissing = reply(&fixture.session, #"{"id":9,"op":"hash"}"#)
        XCTAssertEqual(hashMissing["code"] as? String, "invalid_args")

        fixture.captureBackend.error = .failed("offscreen")
        let failed = reply(&fixture.session, #"{"id":10,"op":"frame","app":"Demo App"}"#)
        XCTAssertEqual(failed["code"] as? String, "failed")
        fixture.captureBackend.error = .notFound("gone")
        let notFound = reply(&fixture.session, #"{"id":11,"op":"hash","app":"Demo App"}"#)
        XCTAssertEqual(notFound["code"] as? String, "not_found")
        fixture.captureBackend.error = .permission
        let permission = reply(&fixture.session, #"{"id":12,"op":"frame","app":"Demo App"}"#)
        XCTAssertEqual(permission["code"] as? String, "permission")
        fixture.captureBackend.error = nil

        let badFormat = reply(&fixture.session, #"{"id":13,"op":"frame","app":"Demo App","format":"gif"}"#)
        XCTAssertEqual(badFormat["code"] as? String, "invalid_args")
        let badMaxWidth = reply(&fixture.session, #"{"id":14,"op":"frame","app":"Demo App","max_width":0}"#)
        XCTAssertEqual(badMaxWidth["code"] as? String, "invalid_args")
    }

    func testCapturePermissionFailsClosed() {
        var fixture = makeFixture(screenRecording: false)
        for line in [
            #"{"id":1,"op":"frame","app":"Demo App"}"#,
            #"{"id":2,"op":"hash","app":"Demo App"}"#,
            #"{"id":3,"op":"fullscreen"}"#,
            #"{"id":4,"op":"display_frame","display":1}"#,
            #"{"id":5,"op":"region","region":[0,0,10,10]}"#,
            #"{"id":6,"op":"screenshot"}"#
        ] {
            let out = reply(&fixture.session, line)
            XCTAssertEqual(out["code"] as? String, "permission", line)
            XCTAssertTrue((out["error"] as? String ?? "").contains("screen recording"), line)
        }
        XCTAssertTrue(fixture.captureBackend.windowCalls.isEmpty)
        XCTAssertTrue(fixture.captureBackend.displayCalls.isEmpty)

        // displays/mirror_status are CoreGraphics metadata and remain available.
        let displays = reply(&fixture.session, #"{"id":7,"op":"displays"}"#)
        XCTAssertTrue(isJSONBool(displays["ok"], true))
        let mirror = reply(&fixture.session, #"{"id":8,"op":"mirror_status"}"#)
        XCTAssertTrue(isJSONBool(mirror["ok"], true))
    }

    func testDisplaysMirrorFullscreenRegionAndScreenshot() {
        var fixture = makeFixture()
        let displays = reply(&fixture.session, #"{"id":1,"op":"displays"}"#)
        XCTAssertTrue(isJSONBool(displays["ok"], true))
        XCTAssertEqual(displays["count"] as? Int, 2)
        XCTAssertEqual(displays["main_display_id"] as? Int, 1)
        let list = displays["displays"] as? [[String: Any]] ?? []
        XCTAssertEqual(list[0]["id"] as? Int, 1)
        XCTAssertEqual(list[0]["display_id"] as? Int, 1)
        XCTAssertEqual(list[0]["origin"] as? [Double], [0, 0])
        XCTAssertEqual(list[0]["pixel_size"] as? [Int], [2000, 1000])
        XCTAssertEqual(list[0]["scale"] as? Double, 2)
        XCTAssertEqual(list[0]["rotation"] as? Double, 0)
        XCTAssertEqual(list[0]["mirror_group"] as? [Int], [1])
        XCTAssertTrue(isJSONBool(list[0]["main"], true))
        XCTAssertEqual(list[1]["rotation"] as? Double, 90)
        XCTAssertEqual(list[1]["mirror_of"] as? Int, 1)

        let mirror = reply(&fixture.session, #"{"id":2,"op":"mirror_status"}"#)
        XCTAssertTrue(isJSONBool(mirror["mirrored"], true))
        XCTAssertEqual(mirror["display_count"] as? Int, 2)
        let groups = mirror["mirror_groups"] as? [[String: Any]] ?? []
        XCTAssertEqual(groups.first?["master"] as? Int, 1)
        XCTAssertEqual(groups.first?["ids"] as? [Int], [1, 2])
        XCTAssertEqual(groups.first?["mirrors"] as? [Int], [2])
        XCTAssertEqual(mirror["display_ids"] as? [Int], [1, 2])

        let full = reply(&fixture.session, #"{"id":3,"op":"fullscreen","max_width":1000}"#)
        XCTAssertTrue(isJSONBool(full["ok"], true))
        XCTAssertEqual(full["display_id"] as? Int, 1)
        XCTAssertEqual(full["origin"] as? [Double], [0, 0])
        XCTAssertEqual(full["width"] as? Int, 1000)
        XCTAssertEqual(full["height"] as? Int, 500)
        XCTAssertEqual(full["scale"] as? Double, 1.0)
        XCTAssertEqual(full["display_scale"] as? Double, 2.0)
        XCTAssertEqual(full["rotation"] as? Double, 0)
        XCTAssertEqual(full["display_name"] as? String, "Main Display")
        XCTAssertEqual(fixture.captureBackend.displayCalls.first?.displayID, 1)
        XCTAssertEqual(fixture.captureBackend.displayCalls.first?.options.maxWidth, 1000)

        let displayFrame = reply(
            &fixture.session, #"{"id":4,"op":"display_frame","display":2,"format":"jpeg"}"#
        )
        XCTAssertTrue(isJSONBool(displayFrame["ok"], true))
        XCTAssertEqual(displayFrame["display_id"] as? Int, 2)
        XCTAssertEqual(displayFrame["origin"] as? [Double], [1000, 0])
        XCTAssertEqual(displayFrame["rotation"] as? Double, 90)
        XCTAssertEqual(displayFrame["width"] as? Int, 800)
        XCTAssertEqual(displayFrame["height"] as? Int, 600)
        XCTAssertEqual(displayFrame["scale"] as? Double, 1.0)
        XCTAssertNotNil(displayFrame["jpeg"] as? String)

        let region = reply(
            &fixture.session,
            #"{"id":5,"op":"region","region":[100,50,200,100],"max_width":100}"#
        )
        XCTAssertTrue(isJSONBool(region["ok"], true))
        XCTAssertEqual(region["display_id"] as? Int, 1)
        XCTAssertEqual(region["origin"] as? [Double], [100, 50])
        XCTAssertEqual(region["region"] as? [Double], [100, 50, 200, 100])
        XCTAssertEqual(region["width"] as? Int, 100)
        XCTAssertEqual(region["height"] as? Int, 50)
        XCTAssertEqual(region["scale"] as? Double, 0.5)
        XCTAssertEqual(region["display_origin"] as? [Double], [0, 0])
        XCTAssertEqual(fixture.captureBackend.displayCalls.last?.region, CGRect(x: 100, y: 50, width: 200, height: 100))

        let secondRegion = reply(
            &fixture.session,
            #"{"id":6,"op":"region","display":2,"x":1100,"y":10,"width":100,"height":100}"#
        )
        XCTAssertTrue(isJSONBool(secondRegion["ok"], true))
        XCTAssertEqual(secondRegion["display_id"] as? Int, 2)
        XCTAssertEqual(secondRegion["width"] as? Int, 100)

        for line in [
            #"{"id":7,"op":"region"}"#,
            #"{"id":8,"op":"region","region":[900,400,200,200]}"#,
            #"{"id":9,"op":"region","display":2,"region":[0,0,100,100]}"#,
            #"{"id":10,"op":"region","display":99,"region":[0,0,10,10]}"#,
            #"{"id":11,"op":"fullscreen","display":"x"}"#,
            #"{"id":12,"op":"region","region":[0,0,0,10]}"#
        ] {
            let out = reply(&fixture.session, line)
            XCTAssertTrue(
                ["invalid_args", "not_found"].contains(out["code"] as? String ?? ""), line
            )
        }

        let shotWindow = reply(&fixture.session, #"{"id":13,"op":"screenshot","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(shotWindow["ok"], true))
        XCTAssertEqual(shotWindow["window"] as? Int, 77)
        XCTAssertEqual(shotWindow["app"] as? String, "Demo App")
        XCTAssertEqual(shotWindow["origin"] as? [Double], [100, 200])

        let shotWindowID = reply(&fixture.session, #"{"id":14,"op":"screenshot","window":77}"#)
        XCTAssertTrue(isJSONBool(shotWindowID["ok"], true))
        XCTAssertEqual(shotWindowID["window"] as? Int, 77)
        XCTAssertEqual(shotWindowID["app"] as? String, "Demo App")

        let shotDefault = reply(&fixture.session, #"{"id":15,"op":"screenshot"}"#)
        XCTAssertTrue(isJSONBool(shotDefault["ok"], true))
        XCTAssertEqual(shotDefault["display_id"] as? Int, 1)

        let shotRegion = reply(
            &fixture.session, #"{"id":16,"op":"screenshot","x":10,"y":20,"width":30,"height":40}"#
        )
        XCTAssertTrue(isJSONBool(shotRegion["ok"], true))
        XCTAssertEqual(shotRegion["region"] as? [Double], [10, 20, 30, 40])
        XCTAssertEqual(shotRegion["display_id"] as? Int, 1)
    }

    func testHealthSessionFieldAndResetClearsCaptureState() {
        let fixture = makeFixture()
        var session = fixture.session
        fixture.probe.status = SessionStatus(block: .locked)
        let health = reply(&session, #"{"id":1,"op":"health"}"#)
        XCTAssertTrue(isJSONBool(health["ok"], true))
        XCTAssertEqual(health["session"] as? String, "locked")

        let resolver = StubAXResolver(.found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        ))
        let reader = StubAXReader(.success(AXReadResult(
            root: AXNode(
                identity: 1, role: "AXWindow", title: "Main",
                frame: AXFrame(x: 0, y: 0, width: 100, height: 100),
                children: [AXNode(
                    identity: 2, role: "AXButton", title: "Go",
                    frame: AXFrame(x: 10, y: 10, width: 20, height: 20)
                )]
            ),
            windowTitle: "Main",
            windowFrame: AXFrame(x: 0, y: 0, width: 100, height: 100)
        )))
        var axSession = opTestSession(
            apps: fixture.apps, windows: fixture.windows, axService: AXQueryService(resolver: resolver, reader: reader)
        )
        let first = reply(&axSession, #"{"id":2,"op":"ax","app":"Demo App"}"#)
        XCTAssertEqual(first["capture_id"] as? String, "c1")
        let reset = reply(&axSession, #"{"id":3,"op":"reset"}"#)
        XCTAssertTrue(isJSONBool(reset["ok"], true))
        let stale = reply(&axSession, #"{"id":4,"op":"element","app":"Demo App","index":2}"#)
        XCTAssertEqual(stale["code"] as? String, "stale")
        let second = reply(&axSession, #"{"id":5,"op":"ax","app":"Demo App"}"#)
        XCTAssertEqual(second["capture_id"] as? String, "c2")
        let query = reply(&axSession, #"{"id":6,"op":"query","app":"Demo App","role":"button"}"#)
        XCTAssertEqual(query["capture_id"] as? String, "c3")
    }

    func testCapturePathRejectsSymlinksTraversalAndMissingParent() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("gd-capture-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let target = dir.appendingPathComponent("target.txt")
        let link = dir.appendingPathComponent("link.png")
        try Data("original".utf8).write(to: target)
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: target)
        XCTAssertThrowsError(try CaptureEncoding.writeFile(
            data: Data("new".utf8), path: link.path
        )) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "denied")
        }
        XCTAssertEqual(try Data(contentsOf: target), Data("original".utf8))
        XCTAssertThrowsError(try CaptureEncoding.writeFile(
            data: Data("x".utf8), path: dir.path + "/../escape.png"
        )) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "invalid_args")
        }
        XCTAssertThrowsError(try CaptureEncoding.writeFile(
            data: Data("x".utf8), path: "relative.png"
        )) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "invalid_args")
        }
        XCTAssertThrowsError(try CaptureEncoding.writeFile(
            data: Data("x".utf8), path: dir.path + "/missing/out.png"
        )) { error in
            XCTAssertEqual((error as? HelperOpError)?.code, "failed")
        }
        let valid = dir.appendingPathComponent("ok.png")
        try CaptureEncoding.writeFile(data: Data("png".utf8), path: valid.path)
        XCTAssertEqual(try Data(contentsOf: valid), Data("png".utf8))
    }
}
