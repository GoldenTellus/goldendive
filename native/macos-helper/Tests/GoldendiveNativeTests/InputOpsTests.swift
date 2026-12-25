import ApplicationServices
import CoreGraphics
import XCTest
@testable import GoldendiveNativeCore

final class InputOpsTests: XCTestCase {
    struct Fixture {
        var session: HelperSession
        let apps: StubRunningApps
        let windows: StubWindowListing
        let axLive: FakeAXLiveBackend
        let inputBackend: FakeInputBackend
        let sessionProbe: StubSessionProbe
    }

    private func makeFixture(
        accessibility: Bool = true,
        screenRecording: Bool = false,
        extraTreeElements: [AXNode] = []
    ) -> Fixture {
        let resolver = StubAXResolver(.found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        ))
        let rootChildren: [AXNode] = [
            AXNode(
                identity: 2, role: "AXButton", title: "Search", enabled: true,
                frame: AXFrame(x: 700, y: 130, width: 68, height: 28)
            ),
            AXNode(
                identity: 3, role: "AXTextField", title: "Query",
                placeholder: "Search", enabled: true,
                frame: AXFrame(x: 10, y: 50, width: 200, height: 24)
            )
        ] + extraTreeElements
        let reader = StubAXReader(.success(AXReadResult(
            root: AXNode(
                identity: 1, role: "AXWindow", title: "Main",
                frame: AXFrame(x: 10, y: 20, width: 640, height: 480),
                children: rootChildren
            ),
            windowTitle: "Main",
            windowFrame: AXFrame(x: 10, y: 20, width: 640, height: 480)
        )))
        let axService = AXQueryService(resolver: resolver, reader: reader)
        let apps = StubRunningApps()
        apps.resolutions["Demo App"] = .found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        )
        apps.infos[123] = AppInfo(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        let windows = StubWindowListing()
        windows.all = [WindowInfo(
            id: 77, pid: 123, app: "Demo App", title: "Main",
            frame: CGRect(x: 0, y: 0, width: 1000, height: 800), scale: 2
        )]
        let axLive = FakeAXLiveBackend()
        let inputBackend = FakeInputBackend()
        let probe = StubSessionProbe()
        var session = opTestSession(
            apps: apps, windows: windows, axLive: axLive, inputBackend: inputBackend,
            displays: StubDisplayCatalog(), sessionProbe: probe, axService: axService,
            accessibility: accessibility, screenRecording: screenRecording
        )
        _ = handleLine(&session, #"{"id":1,"op":"ax","app":"Demo App"}"#)
        axLive.elementsToReturn = [
            makeElement(
                role: "AXWindow", title: "Main",
                frame: AXFrame(x: 10, y: 20, width: 640, height: 480)
            ),
            makeElement(
                role: "AXButton", title: "Search",
                frame: AXFrame(x: 700, y: 130, width: 68, height: 28)
            ),
            makeElement(
                role: "AXTextField", title: "Query", placeholder: "Search",
                frame: AXFrame(x: 10, y: 50, width: 200, height: 24)
            )
        ] + extraLiveElements(extraTreeElements)
        return Fixture(
            session: session, apps: apps, windows: windows, axLive: axLive,
            inputBackend: inputBackend, sessionProbe: probe
        )
    }

    private func extraLiveElements(_ nodes: [AXNode]) -> [AXLiveElement] {
        nodes.map { node in
            makeElement(
                role: node.role, title: node.title, placeholder: node.placeholder,
                frame: node.frame
            )
        }
    }

    private func reply(_ fixture: inout Fixture, _ line: String) -> [String: Any] {
        jsonObject(outcomeReply(handleLine(&fixture.session, line))!)
    }

    func testTypetargetFocusedFieldAndShape() {
        var fixture = makeFixture()
        let fieldIndex = 2
        let field = fixture.axLive.elementsToReturn[fieldIndex]
        fixture.axLive.focused = field
        fixture.axLive.settable[FakeAXLiveBackend.key(field)] = [kAXSelectedTextAttribute]
        let out = reply(&fixture, #"{"id":2,"op":"typetarget","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(out["ok"], true))
        XCTAssertTrue(isJSONBool(out["found"], true))
        XCTAssertEqual(out["fields"] as? Int, 1)
        XCTAssertEqual(out["focused_role"] as? String, "AXTextField")
        XCTAssertEqual(out["role"] as? String, "AXTextField")
        XCTAssertEqual(out["label"] as? String, "Search")
        XCTAssertEqual(out["source"] as? String, "focused")
        XCTAssertFalse(isJSONBool(out["secure"], true))
        XCTAssertFalse(isJSONBool(out["focus_secure"], true))
        XCTAssertEqual(out["window"] as? String, "Main")
        XCTAssertNil(out["refusal"])
    }

    func testTypetargetAndTypeRefuseSecureFocus() {
        var fixture = makeFixture()
        let secureHandle = elementHandle()
        let secure = makeElement(
            handle: secureHandle, role: "AXTextField", subrole: "AXSecureTextField",
            title: "Password"
        )
        fixture.axLive.focused = secure
        let target = reply(&fixture, #"{"id":2,"op":"typetarget","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(target["ok"], true))
        XCTAssertTrue(isJSONBool(target["secure"], true))
        XCTAssertTrue(isJSONBool(target["focus_secure"], true))
        XCTAssertFalse(isJSONBool(target["found"], true))
        XCTAssertTrue(isJSONBool(target["refused"], true))
        XCTAssertNotNil(target["refusal"] as? String)
        XCTAssertNil(target["label"])
        XCTAssertEqual(target["focused_role"] as? String, "AXTextField")

        let typed = reply(
            &fixture,
            #"{"id":3,"op":"type","app":"Demo App","text":"super-secret-password"}"#
        )
        XCTAssertEqual(typed["code"] as? String, "denied")
        XCTAssertFalse((typed["error"] as? String ?? "").contains("super-secret-password"))
        XCTAssertTrue(fixture.inputBackend.keyBatches.isEmpty)
        XCTAssertFalse(
            String(data: outcomeReply(handleLine(
                &fixture.session, #"{"id":4,"op":"shutdown"}"#
            ))!.encodedLine(), encoding: .utf8)!.contains("super-secret-password")
        )
    }

    func testTypetargetAmbiguousRefusalAndTypeRejects() {
        let extra = AXNode(
            identity: 9, role: "AXTextField", title: "Second",
            frame: AXFrame(x: 10, y: 100, width: 200, height: 24)
        )
        var fixture = makeFixture(extraTreeElements: [extra])
        let target = reply(&fixture, #"{"id":2,"op":"typetarget","app":"Demo App"}"#)
        XCTAssertTrue(isJSONBool(target["ok"], true))
        XCTAssertEqual(target["fields"] as? Int, 2)
        XCTAssertFalse(isJSONBool(target["found"], true))
        XCTAssertNotNil(target["refusal"] as? String)
        let typed = reply(&fixture, #"{"id":3,"op":"type","app":"Demo App","text":"hello"}"#)
        XCTAssertEqual(typed["code"] as? String, "invalid_args")
        XCTAssertTrue(fixture.inputBackend.keyBatches.isEmpty)
    }

    func testTypeUsesAXInsertWithReadback() {
        var fixture = makeFixture()
        let field = fixture.axLive.elementsToReturn[2]
        fixture.axLive.focused = field
        let key = FakeAXLiveBackend.key(field)
        fixture.axLive.settable[key] = [kAXSelectedTextAttribute, kAXValueAttribute]
        fixture.axLive.values[key] = "old"
        let out = reply(&fixture, #"{"id":2,"op":"type","app":"Demo App","text":"你好 🙂"}"#)
        XCTAssertTrue(isJSONBool(out["ok"], true))
        XCTAssertEqual(out["via"] as? String, "ax-insert")
        XCTAssertTrue(isJSONBool(out["verified"], true))
        XCTAssertEqual(out["effect"] as? String, "confirmed")
        XCTAssertEqual(out["chars"] as? Int, 4)
        XCTAssertNil(out["text"])
        XCTAssertEqual(fixture.axLive.values[key], "old你好 🙂")
        XCTAssertTrue(fixture.inputBackend.keyBatches.isEmpty)
    }

    func testTypeFallsBackToUnicodeKeyEventsWithoutEchoingText() {
        var fixture = makeFixture()
        let field = fixture.axLive.elementsToReturn[2]
        fixture.axLive.focused = field
        fixture.axLive.setSelectedHandler = { _, _ in false }
        let out = reply(
            &fixture, #"{"id":2,"op":"type","app":"Demo App","text":"你🙂\n"}"#
        )
        XCTAssertTrue(isJSONBool(out["ok"], true))
        XCTAssertEqual(out["via"] as? String, "pid-events")
        XCTAssertFalse(isJSONBool(out["verified"], true))
        XCTAssertEqual(out["effect"] as? String, "unverifiable")
        XCTAssertEqual(fixture.inputBackend.keyBatches.count, 1)
        let strokes = fixture.inputBackend.keyBatches[0]
        XCTAssertEqual(strokes.count, 3)
        XCTAssertEqual(strokes[0].keyCode, 0)
        XCTAssertEqual(strokes[0].unicode, Array("你".utf16))
        XCTAssertEqual(strokes[1].unicode, Array("🙂".utf16))
        XCTAssertEqual(strokes[2].keyCode, 36)
        let encoded = String(
            data: try! JSONSerialization.data(withJSONObject: out), encoding: .utf8
        ) ?? ""
        XCTAssertFalse(encoded.contains("你🙂"))
    }

    func testTypeUsesClickedFieldAndClickedFocus() {
        var fixture = makeFixture()
        let field = fixture.axLive.elementsToReturn[2]
        fixture.axLive.hitElement = field
        fixture.axLive.settable[FakeAXLiveBackend.key(field)] = [
            kAXSelectedTextAttribute, kAXValueAttribute
        ]
        let click = reply(&fixture, #"{"id":2,"op":"click","app":"Demo App","target":[400,400]}"#)
        XCTAssertTrue(isJSONBool(click["ok"], true))
        let target = reply(&fixture, #"{"id":3,"op":"typetarget","app":"Demo App"}"#)
        XCTAssertEqual(target["source"] as? String, "clicked")
        XCTAssertTrue(isJSONBool(target["found"], true))

        _ = reply(&fixture, #"{"id":31,"op":"reset"}"#)
        let afterReset = reply(&fixture, #"{"id":32,"op":"typetarget","app":"Demo App"}"#)
        XCTAssertEqual(afterReset["source"] as? String, "only")
        fixture.axLive.hitElement = field

        let groupHandle = elementHandle()
        let group = makeElement(
            handle: groupHandle, role: "AXGroup",
            frame: AXFrame(x: 10, y: 10, width: 100, height: 100)
        )
        fixture.axLive.hitElement = group
        fixture.axLive.focused = group
        fixture.axLive.parents[FakeAXLiveBackend.key(group)] = fixture.axLive.elementsToReturn[0]
        let click2 = reply(&fixture, #"{"id":4,"op":"click","app":"Demo App","target":[50,50]}"#)
        XCTAssertTrue(isJSONBool(click2["ok"], true))
        let target2 = reply(&fixture, #"{"id":5,"op":"typetarget","app":"Demo App"}"#)
        XCTAssertEqual(target2["source"] as? String, "clicked_focus")
        let typed = reply(&fixture, #"{"id":6,"op":"type","app":"Demo App","text":"abc"}"#)
        XCTAssertTrue(isJSONBool(typed["ok"], true))
        XCTAssertEqual(typed["via"] as? String, "pid-events")
    }

    func testClickCoordinateConversionValidationAndFailClosed() {
        var fixture = makeFixture(accessibility: false)
        let denied = reply(
            &fixture, #"{"id":2,"op":"click","app":"Demo App","target":[10,20]}"#
        )
        XCTAssertEqual(denied["code"] as? String, "permission")

        fixture = makeFixture()
        fixture.sessionProbe.status = SessionStatus(block: .locked)
        let locked = reply(
            &fixture, #"{"id":3,"op":"click","app":"Demo App","target":[10,20]}"#
        )
        XCTAssertEqual(locked["code"] as? String, "screen_locked")

        fixture.sessionProbe.status = SessionStatus(block: nil)
        fixture.inputBackend.secureInputEnabled = true
        let secure = reply(
            &fixture, #"{"id":4,"op":"click","app":"Demo App","target":[10,20]}"#
        )
        XCTAssertEqual(secure["code"] as? String, "denied")
        fixture.inputBackend.secureInputEnabled = false

        let missingApp = reply(&fixture, #"{"id":5,"op":"click","target":[10,20]}"#)
        XCTAssertEqual(missingApp["code"] as? String, "invalid_args")
        let missingTarget = reply(&fixture, #"{"id":6,"op":"click","app":"Demo App"}"#)
        XCTAssertEqual(missingTarget["code"] as? String, "invalid_args")
        XCTAssertTrue((missingTarget["error"] as? String ?? "").contains("click requires target"))
        let badModifier = reply(
            &fixture,
            #"{"id":7,"op":"click","app":"Demo App","target":[10,20],"modifiers":["hyper"]}"#
        )
        XCTAssertEqual(badModifier["code"] as? String, "invalid_args")

        fixture.windows.mainOverrides[123] = WindowInfo(
            id: 88, pid: 123, app: "Demo App", title: "Main",
            frame: CGRect(x: 100, y: 200, width: 400, height: 300), scale: 2
        )
        let converted = reply(
            &fixture,
            #"{"id":8,"op":"click","app":"Demo App","target":[400,300],"window":88,"size":[800,600],"button":"right","count":2,"hold_ms":30,"modifiers":["cmd","shift"]}"#
        )
        XCTAssertTrue(isJSONBool(converted["ok"], true))
        XCTAssertEqual(converted["x"] as? Double, 300)
        XCTAssertEqual(converted["y"] as? Double, 350)
        XCTAssertEqual(converted["button"] as? String, "right")
        XCTAssertEqual(converted["count"] as? Int, 2)
        XCTAssertEqual(converted["hold_ms"] as? Int, 30)
        XCTAssertEqual(converted["window"] as? Int, 88)
        let downs = fixture.inputBackend.mouseSteps.filter {
            if case .down = $0 { return true }
            return false
        }
        XCTAssertEqual(downs.count, 2)
        guard case .down(let point, _, _, let flagsRaw)? = downs.first else {
            return XCTFail("expected mouse down")
        }
        XCTAssertEqual(point, CGPoint(x: 300, y: 350))
        XCTAssertEqual(flagsRaw, CGEventFlags([.maskCommand, .maskShift]).rawValue)

        fixture.inputBackend.frontmost = 999
        let needsFocus = reply(
            &fixture,
            #"{"id":9,"op":"click","app":"Demo App","target":[1,2],"route":"foreground"}"#
        )
        XCTAssertEqual(needsFocus["code"] as? String, "needs_focus")
        fixture.inputBackend.frontmost = 123
        let foreground = reply(
            &fixture,
            #"{"id":10,"op":"click","app":"Demo App","target":[1,2],"route":"foreground"}"#
        )
        XCTAssertTrue(isJSONBool(foreground["ok"], true))
        XCTAssertEqual(foreground["via"] as? String, "hid-events")
        let sky = reply(
            &fixture,
            #"{"id":11,"op":"click","app":"Demo App","target":[1,2],"route":"skylight"}"#
        )
        XCTAssertEqual(sky["code"] as? String, "unsupported")
    }

    func testDragPlanAndValidation() {
        var fixture = makeFixture()
        fixture.windows.mainOverrides[123] = WindowInfo(
            id: 88, pid: 123, app: "Demo App", title: "Main",
            frame: CGRect(x: 100, y: 200, width: 400, height: 300), scale: 2
        )
        let out = reply(
            &fixture,
            #"{"id":2,"op":"drag","app":"Demo App","from":[0,0],"to":[400,300],"window":88,"size":[800,600],"modifiers":["alt"]}"#
        )
        XCTAssertTrue(isJSONBool(out["ok"], true))
        XCTAssertEqual(out["steps"] as? Int, 14)
        XCTAssertEqual(out["from"] as? [Double], [100, 200])
        XCTAssertEqual(out["to"] as? [Double], [300, 350])
        let drags = fixture.inputBackend.mouseSteps.filter {
            if case .drag = $0 { return true }
            return false
        }
        XCTAssertEqual(drags.count, 14)

        let missing = reply(&fixture, #"{"id":3,"op":"drag","app":"Demo App","from":[0,0]}"#)
        XCTAssertEqual(missing["code"] as? String, "invalid_args")
        XCTAssertTrue((missing["error"] as? String ?? "").contains("drag requires"))
        let badSteps = reply(
            &fixture,
            #"{"id":4,"op":"drag","app":"Demo App","from":[0,0],"to":[1,1],"steps":1}"#
        )
        XCTAssertEqual(badSteps["code"] as? String, "invalid_args")
    }

    func testScrollPointElementAndValidation() {
        var fixture = makeFixture()
        let point = reply(
            &fixture,
            #"{"id":2,"op":"scroll","app":"Demo App","target":[10,20],"direction":"up","pages":2}"#
        )
        XCTAssertTrue(isJSONBool(point["ok"], true))
        XCTAssertEqual(point["direction"] as? String, "up")
        XCTAssertEqual(point["pages"] as? Int, 2)
        XCTAssertEqual(point["ticks"] as? Int, 12)
        XCTAssertEqual(fixture.inputBackend.scrollTicks.count, 12)
        XCTAssertTrue(fixture.inputBackend.scrollTicks.allSatisfy { $0.tick.dy > 0 })

        let field = fixture.axLive.elementsToReturn[2]
        fixture.axLive.actionsByElement[FakeAXLiveBackend.key(field)] = ["AXScrollDownByPage"]
        let element = reply(
            &fixture,
            #"{"id":3,"op":"scroll","app":"Demo App","target":3,"direction":"down"}"#
        )
        XCTAssertTrue(isJSONBool(element["ok"], true))
        XCTAssertEqual(element["via"] as? String, "ax-scroll")
        XCTAssertEqual(element["action"] as? String, "AXScrollDownByPage")
        XCTAssertEqual(fixture.axLive.performCalls.last?.action, "AXScrollDownByPage")

        for line in [
            #"{"id":4,"op":"scroll","app":"Demo App"}"#,
            #"{"id":5,"op":"scroll","app":"Demo App","target":[1,2],"direction":"sideways"}"#,
            #"{"id":6,"op":"scroll","app":"Demo App","target":[1,2],"pages":0}"#,
            #"{"id":7,"op":"scroll","app":"Demo App","target":[1,2],"pages":"two"}"#
        ] {
            let bad = reply(&fixture, line)
            XCTAssertEqual(bad["code"] as? String, "invalid_args", line)
        }
    }

    func testKeyRepeatModifiersSecureFocusAndFocusGuard() {
        var fixture = makeFixture()
        let out = reply(
            &fixture,
            #"{"id":2,"op":"key","app":"Demo App","key":"super+a","repeat":3}"#
        )
        XCTAssertTrue(isJSONBool(out["ok"], true))
        XCTAssertEqual(out["pressed"] as? Int, 3)
        XCTAssertEqual(fixture.inputBackend.keyBatches.count, 3)
        let stroke = fixture.inputBackend.keyBatches[0][0]
        XCTAssertEqual(stroke.keyCode, 0)
        XCTAssertEqual(stroke.flagsRaw, CGEventFlags.maskCommand.rawValue)

        for line in [
            #"{"id":3,"op":"key","app":"Demo App","key":"a","repeat":0}"#,
            #"{"id":4,"op":"key","app":"Demo App","key":"a","repeat":201}"#,
            #"{"id":5,"op":"key","app":"Demo App","key":"hyper+a"}"#,
            #"{"id":6,"op":"key","app":"Demo App","key":"nope"}"#,
            #"{"id":7,"op":"key","app":"Demo App"}"#
        ] {
            let bad = reply(&fixture, line)
            XCTAssertEqual(bad["code"] as? String, "invalid_args", line)
        }

        let secure = makeElement(
            role: "AXTextField", subrole: "AXSecureTextField", title: "Password"
        )
        fixture.axLive.focused = secure
        let denied = reply(&fixture, #"{"id":8,"op":"key","app":"Demo App","key":"a"}"#)
        XCTAssertEqual(denied["code"] as? String, "denied")
        fixture.axLive.focused = nil

        // Target takes front and opens a new window: focus remains, no restore.
        fixture.inputBackend.frontmost = 999
        fixture.inputBackend.snapshots[123] = FocusWindowSnapshot(
            normalIDs: [1], panelIDs: []
        )
        let backend = fixture.inputBackend
        backend.onPostKeys = {
            backend.frontmost = 123
            backend.snapshots[123] = FocusWindowSnapshot(
                normalIDs: [1, 2], panelIDs: []
            )
        }
        let opened = reply(&fixture, #"{"id":9,"op":"key","app":"Demo App","key":"Escape"}"#)
        XCTAssertTrue(isJSONBool(opened["focusTaken"], true))
        XCTAssertTrue(isJSONBool(opened["frontChanged"], true))
        XCTAssertTrue((opened["frontChangedReason"] as? String ?? "").contains("new window"))
        XCTAssertTrue(fixture.inputBackend.activateCalls.isEmpty)

        // Target takes front without a new window: previous app restored.
        fixture.inputBackend.frontmost = 999
        fixture.inputBackend.snapshots[123] = FocusWindowSnapshot(
            normalIDs: [1], panelIDs: []
        )
        fixture.inputBackend.activateCalls = []
        backend.onPostKeys = {
            backend.frontmost = 123
        }
        let restored = reply(&fixture, #"{"id":10,"op":"key","app":"Demo App","key":"Escape"}"#)
        XCTAssertTrue(isJSONBool(restored["focusTaken"], true))
        XCTAssertEqual(fixture.inputBackend.activateCalls, [999])
        XCTAssertTrue((restored["frontChangedReason"] as? String ?? "").contains("restored"))
    }

    func testTypeAndKeyFailClosedPermissionsFrontmostAndEmptyText() {
        var fixture = makeFixture(accessibility: false)
        let noPerm = reply(&fixture, #"{"id":2,"op":"type","app":"Demo App","text":"x"}"#)
        XCTAssertEqual(noPerm["code"] as? String, "permission")
        let noPermKey = reply(&fixture, #"{"id":3,"op":"key","app":"Demo App","key":"a"}"#)
        XCTAssertEqual(noPermKey["code"] as? String, "permission")
        let noPermTarget = reply(&fixture, #"{"id":4,"op":"typetarget","app":"Demo App"}"#)
        XCTAssertEqual(noPermTarget["code"] as? String, "permission")

        fixture = makeFixture()
        let missingText = reply(&fixture, #"{"id":5,"op":"type","app":"Demo App"}"#)
        XCTAssertEqual(missingText["code"] as? String, "invalid_args")
        let empty = reply(&fixture, #"{"id":6,"op":"type","app":"Demo App","text":""}"#)
        XCTAssertTrue(isJSONBool(empty["ok"], true))
        XCTAssertEqual(empty["chars"] as? Int, 0)

        fixture.inputBackend.frontmost = 999
        let needsFocus = reply(
            &fixture, #"{"id":7,"op":"type","app":"Demo App","text":"x","route":"foreground"}"#
        )
        XCTAssertEqual(needsFocus["code"] as? String, "needs_focus")
        let keyNeedsFocus = reply(
            &fixture, #"{"id":8,"op":"key","app":"Demo App","key":"a","route":"foreground"}"#
        )
        XCTAssertEqual(keyNeedsFocus["code"] as? String, "needs_focus")

        fixture.sessionProbe.status = SessionStatus(block: .locked)
        let locked = reply(&fixture, #"{"id":9,"op":"key","app":"Demo App","key":"a"}"#)
        XCTAssertEqual(locked["code"] as? String, "screen_locked")
    }
}
