import XCTest
@testable import GoldendiveNativeCore

final class AXOpsTests: XCTestCase {
    private func makeService() -> (AXQueryService, StubAXResolver, StubAXReader) {
        let resolver = StubAXResolver(.found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        ))
        let reader = StubAXReader(.success(AXReadResult(
            root: AXNode(
                identity: 1, role: "AXWindow", title: "Main",
                frame: AXFrame(x: 10, y: 20, width: 640, height: 480),
                children: [
                    AXNode(
                        identity: 2, role: "AXButton", title: "Search", enabled: true,
                        frame: AXFrame(x: 700, y: 130, width: 68, height: 28)
                    ),
                    AXNode(identity: 3, role: "AXSecureTextField", title: "Password"),
                    AXNode(
                        identity: 4, role: "AXTextField", title: "Query",
                        placeholder: "Search", enabled: true,
                        frame: AXFrame(x: 10, y: 50, width: 200, height: 24)
                    )
                ]
            ),
            windowTitle: "Main",
            windowFrame: AXFrame(x: 10, y: 20, width: 640, height: 480)
        )))
        let service = AXQueryService(resolver: resolver, reader: reader)
        return (service, resolver, reader)
    }

    private func liveElements() -> [AXLiveElement] {
        [
            makeElement(
                role: "AXWindow", title: "Main",
                frame: AXFrame(x: 10, y: 20, width: 640, height: 480)
            ),
            makeElement(
                role: "AXButton", title: "Search", frame: AXFrame(x: 700, y: 130, width: 68, height: 28)
            ),
            makeElement(
                role: "AXTextField", title: "Query", placeholder: "Search",
                frame: AXFrame(x: 10, y: 50, width: 200, height: 24)
            )
        ]
    }

    private func makeSession(
        accessibility: Bool = true,
        axLive: FakeAXLiveBackend = FakeAXLiveBackend()
    ) -> (HelperSession, StubRunningApps, FakeAXLiveBackend, AXQueryService) {
        let (service, _, _) = makeService()
        let apps = StubRunningApps()
        apps.resolutions["Demo App"] = .found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        )
        axLive.elementsToReturn = liveElements()
        let session = opTestSession(
            apps: apps, axLive: axLive, axService: service,
            accessibility: accessibility
        )
        return (session, apps, axLive, service)
    }

    private func capture(_ session: inout HelperSession) -> [String: Any] {
        let reply = outcomeReply(handleLine(&session, #"{"id":1,"op":"ax","app":"Demo App"}"#))
        return jsonObject(reply!)
    }

    func testQueryFiltersAndStoresCaptureWithoutSecureFields() {
        var (session, _, _, service) = makeSession()
        let line = #"{"id":2,"op":"query","app":"Demo App","role":"button"}"#
        guard let reply = outcomeReply(handleLine(&session, line)) else {
            return XCTFail("expected query reply")
        }
        let object = jsonObject(reply)
        XCTAssertTrue(isJSONBool(object["ok"], true))
        XCTAssertEqual(object["count"] as? Int, 1)
        XCTAssertEqual(object["total"] as? Int, 3)
        XCTAssertEqual(object["capture_id"] as? String, "c1")
        let elements = object["elements"] as? [[String: Any]] ?? []
        XCTAssertEqual(elements.first?["title"] as? String, "Search")
        XCTAssertEqual(elements.first?["n"] as? Int, 2)
        XCTAssertNil(elements.first?["value"])
        XCTAssertNotNil(service.captures.record(for: "c1"))

        let query = #"{"id":3,"op":"query","app":"Demo App","text":"password"}"#
        let filtered = jsonObject(outcomeReply(handleLine(&session, query))!)
        XCTAssertEqual(filtered["count"] as? Int, 0)
        let missing = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":4,"op":"query"}"#
        ))!)
        XCTAssertEqual(missing["code"] as? String, "invalid_args")
    }

    func testQueryPermissionFailsClosedBeforeResolving() {
        var (session, _, _, service) = makeSession(accessibility: false)
        let reply = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":1,"op":"query","app":"Demo App"}"#
        ))!)
        XCTAssertEqual(reply["code"] as? String, "permission")
        XCTAssertEqual((reply["error"] as? String)?.hasPrefix("permission:"), true)
        XCTAssertNil(service.captures.record(for: "c1"))
    }

    func testElementIndexAndWant() {
        var (session, _, _, _) = makeSession()
        _ = capture(&session)
        let indexReply = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":2,"op":"element","app":"Demo App","index":2}"#
        ))!)
        XCTAssertTrue(isJSONBool(indexReply["ok"], true))
        XCTAssertEqual(indexReply["x"] as? Double, 734)
        XCTAssertEqual(indexReply["y"] as? Double, 144)
        XCTAssertEqual(indexReply["label"] as? String, "Search")
        XCTAssertEqual(indexReply["role"] as? String, "button")
        XCTAssertEqual(indexReply["capture_id"] as? String, "c1")
        XCTAssertEqual(indexReply["n"] as? Int, 2)

        let tokenReply = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":3,"op":"element","app":"Demo App","target":"c1:3"}"#
        ))!)
        XCTAssertEqual(tokenReply["label"] as? String, "Query")
        XCTAssertEqual(tokenReply["role"] as? String, "text field")

        let wantReply = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":4,"op":"element","app":"Demo App","want":{"text":"Search"}}"#
        ))!)
        XCTAssertTrue(isJSONBool(wantReply["ok"], true))
        XCTAssertEqual(wantReply["x"] as? Double, 734)
        XCTAssertEqual(wantReply["role"] as? String, "button")
    }

    func testElementStaleAndInvalidIndexes() {
        var (session, _, axLive, _) = makeSession()
        _ = capture(&session)
        axLive.elementsToReturn[1] = makeElement(
            role: "AXButton", title: "Changed", frame: AXFrame(x: 700, y: 130, width: 68, height: 28)
        )
        let stale = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":2,"op":"element","app":"Demo App","index":2}"#
        ))!)
        XCTAssertEqual(stale["code"] as? String, "stale")

        axLive.elementsToReturn = Array(liveElements().prefix(1))
        let shrunk = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":3,"op":"element","app":"Demo App","index":2}"#
        ))!)
        XCTAssertEqual(shrunk["code"] as? String, "stale")

        let missing = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":4,"op":"element","app":"Demo App","index":99}"#
        ))!)
        XCTAssertEqual(missing["code"] as? String, "not_found")

        let noTarget = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":5,"op":"element","app":"Demo App"}"#
        ))!)
        XCTAssertEqual(noTarget["code"] as? String, "invalid_args")
        let badWant = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":6,"op":"element","app":"Demo App","want":{}}"#
        ))!)
        XCTAssertEqual(badWant["code"] as? String, "invalid_args")
    }

    func testActPressFocusMenuGuardAndFailures() throws {
        var (session, _, axLive, _) = makeSession()
        _ = capture(&session)
        let button = axLive.elementsToReturn[1]
        axLive.actionsByElement[FakeAXLiveBackend.key(button)] = ["AXPress"]
        let press = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":2,"op":"act","app":"Demo App","index":2,"action":"press"}"#
        ))!)
        XCTAssertTrue(isJSONBool(press["ok"], true))
        XCTAssertEqual(press["action"] as? String, "AXPress")
        XCTAssertEqual(press["via"] as? String, "ax-press")
        XCTAssertEqual(axLive.performCalls.count, 1)

        let field = axLive.elementsToReturn[2]
        let focus = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":3,"op":"act","app":"Demo App","index":3,"action":"focus"}"#
        ))!)
        XCTAssertEqual(focus["via"] as? String, "ax-focus")
        XCTAssertEqual(axLive.setFocusedCalls, [FakeAXLiveBackend.key(field)])

        let unsupported = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":4,"op":"act","app":"Demo App","index":2,"action":"AXShowMenu"}"#
        ))!)
        XCTAssertEqual(unsupported["code"] as? String, "failed")

        let unknown = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":5,"op":"act","app":"Demo App","index":2,"action":"explode"}"#
        ))!)
        XCTAssertEqual(unknown["code"] as? String, "invalid_args")

        // Menu bar items are refused.
        axLive.elementsToReturn[1] = makeElement(
            role: "AXButton", title: "Search", frame: AXFrame(x: 700, y: 130, width: 68, height: 28),
            inMenuBar: true
        )
        let menu = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":6,"op":"act","app":"Demo App","index":2}"#
        ))!)
        XCTAssertEqual(menu["code"] as? String, "denied")

        // A secure live element is refused even if it matches a snapshot role.
        _ = capture(&session)
        axLive.elementsToReturn[1] = makeElement(
            role: "AXButton", subrole: "AXSecureTextField", title: "Search",
            frame: AXFrame(x: 700, y: 130, width: 68, height: 28)
        )
        let secure = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":7,"op":"act","app":"Demo App","index":2}"#
        ))!)
        XCTAssertEqual(secure["code"] as? String, "denied")
    }

    func testActPermissionAndUnknownActionFailClosed() {
        var (session, _, _, _) = makeSession(accessibility: false)
        let reply = jsonObject(outcomeReply(handleLine(
            &session, #"{"id":2,"op":"act","app":"Demo App","index":2}"#
        ))!)
        XCTAssertEqual(reply["code"] as? String, "permission")
    }

    private func makeClickInput(
        axLive: FakeAXLiveBackend, apps: StubRunningApps, inputBackend: FakeInputBackend
    ) -> (InputService, AXQueryService) {
        var service = makeService().0
        let axReply = service.handle(
            id: 1, fields: ["app": "Demo App"], accessibility: true
        )
        XCTAssertTrue(JSONSupport.bool(jsonObject(axReply)["ok"]) ?? false)
        axLive.elementsToReturn = liveElements()
        let windows = StubWindowListing()
        windows.all = [WindowInfo(
            id: 77, pid: 123, app: "Demo App", title: "Main",
            frame: CGRect(x: 0, y: 0, width: 1000, height: 800), scale: 2
        )]
        inputBackend.frontmost = 123
        let input = InputService(
            apps: apps, windows: windows, captures: service.captures,
            live: axLive, backend: inputBackend, session: StubSessionProbe()
        )
        return (input, service)
    }

    func testClickElementPrefersAXPressThenFallsBackToPointer() {
        let (_, apps, axLive, _) = makeSession()
        let inputBackend = FakeInputBackend()
        let (input, _) = makeClickInput(axLive: axLive, apps: apps, inputBackend: inputBackend)
        let button = axLive.elementsToReturn[1]
        axLive.actionsByElement[FakeAXLiveBackend.key(button)] = ["AXPress"]
        let pressReply = jsonObject(input.handleClick(
            id: 2, fields: ["app": "Demo App", "target": 2], accessibility: true
        ))
        XCTAssertTrue(isJSONBool(pressReply["ok"], true))
        XCTAssertEqual(pressReply["via"] as? String, "ax-press")
        XCTAssertTrue(inputBackend.mouseSteps.isEmpty)

        axLive.actionsByElement[FakeAXLiveBackend.key(button)] = []
        let fallbackReply = jsonObject(input.handleClick(
            id: 3, fields: ["app": "Demo App", "target": 2, "count": 2], accessibility: true
        ))
        XCTAssertTrue(isJSONBool(fallbackReply["ok"], true))
        XCTAssertEqual(fallbackReply["via"] as? String, "pid-events")
        XCTAssertEqual(fallbackReply["x"] as? Double, 734)
        XCTAssertEqual(fallbackReply["y"] as? Double, 144)
        XCTAssertFalse(inputBackend.mouseSteps.isEmpty)
    }

    func testElementClickEditableFocusAndMenuBarDenial() {
        let (_, apps, axLive, _) = makeSession()
        let inputBackend = FakeInputBackend()
        let (input, _) = makeClickInput(axLive: axLive, apps: apps, inputBackend: inputBackend)
        let reply = jsonObject(input.handleClick(
            id: 2, fields: ["app": "Demo App", "target": 3], accessibility: true
        ))
        XCTAssertTrue(isJSONBool(reply["ok"], true))
        XCTAssertEqual(reply["via"] as? String, "ax-focus")
        XCTAssertEqual(axLive.setFocusedCalls.count, 1)

        axLive.elementsToReturn[2] = makeElement(
            role: "AXTextField", title: "Query", placeholder: "Search",
            frame: AXFrame(x: 10, y: 50, width: 200, height: 24), inMenuBar: true
        )
        let denied = jsonObject(input.handleClick(
            id: 3, fields: ["app": "Demo App", "target": 3], accessibility: true
        ))
        XCTAssertEqual(denied["code"] as? String, "denied")
    }

}

