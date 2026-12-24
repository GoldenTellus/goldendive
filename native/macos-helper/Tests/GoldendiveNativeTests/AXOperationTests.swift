import XCTest
@testable import GoldendiveNativeCore
final class AXOperationTests: XCTestCase {
    private func makeService(
        resolution: AXAppResolution = .found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        ),
        read: Result<AXReadResult, AXReadError> = .success(
            AXReadResult(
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
            )
        )
    ) -> (StubAXResolver, StubAXReader, AXQueryService) {
        let resolver = StubAXResolver(resolution)
        let reader = StubAXReader(read)
        return (resolver, reader, AXQueryService(resolver: resolver, reader: reader))
    }

    func testMissingOrInvalidAppIsInvalidArgs() {
        for line in [
            #"{"id":1,"op":"ax"}"#,
            #"{"id":2,"op":"ax","app":42}"#,
            #"{"id":3,"op":"ax","app":"   "}"#
        ] {
            let (resolver, reader, service) = makeService()
            var session = makeSession(accessibility: false, axService: service)
            guard let reply = outcomeReply(handleLine(&session, line)) else {
                return XCTFail("expected reply for \(line)")
            }
            let object = jsonObject(reply)
            XCTAssertTrue(isJSONBool(object["ok"], false), line)
            XCTAssertEqual(object["code"] as? String, "invalid_args", line)
            XCTAssertEqual(resolver.calls, 0, line)
            XCTAssertEqual(reader.calls, 0, line)
        }
    }

    func testPermissionDeniedFailsClosedWithoutPromptingOrResolving() {
        let (resolver, reader, service) = makeService()
        var session = makeSession(token: "s3cret-token", accessibility: false, axService: service)
        let line = #"{"id":1,"op":"ax","app":"Safari","auth":"s3cret-token"}"#
        guard let reply = outcomeReply(handleLine(&session, line)) else {
            return XCTFail("expected reply")
        }
        let object = jsonObject(reply)
        XCTAssertTrue(isJSONBool(object["ok"], false))
        XCTAssertEqual(object["code"] as? String, "permission")
        XCTAssertEqual(object["error"] as? String, "permission: accessibility permission is not granted")
        XCTAssertEqual(resolver.calls, 0)
        XCTAssertEqual(reader.calls, 0)
        let encoded = String(data: reply.encodedLine(), encoding: .utf8) ?? ""
        XCTAssertFalse(encoded.contains("s3cret-token"))
    }

    func testNotFoundAndAmbiguousResolution() {
        let missing = makeService(resolution: .notFound)
        var missingSession = makeSession(axService: missing.2)
        guard let missingReply = outcomeReply(
            handleLine(&missingSession, #"{"id":1,"op":"ax","app":"Ghost App"}"#)
        ) else { return XCTFail("expected not_found reply") }
        let missingObject = jsonObject(missingReply)
        XCTAssertEqual(missingObject["code"] as? String, "not_found")
        XCTAssertTrue((missingObject["error"] as? String)?.hasPrefix("not_found:") == true)
        XCTAssertEqual(missing.1.calls, 0)

        let ambiguous = makeService(resolution: .ambiguous(3))
        var ambiguousSession = makeSession(axService: ambiguous.2)
        guard let ambiguousReply = outcomeReply(
            handleLine(&ambiguousSession, #"{"id":2,"op":"ax","app":"Safari"}"#)
        ) else { return XCTFail("expected ambiguous reply") }
        let ambiguousObject = jsonObject(ambiguousReply)
        XCTAssertEqual(ambiguousObject["code"] as? String, "ambiguous")
        XCTAssertTrue((ambiguousObject["error"] as? String)?.contains("(3)") == true)
        XCTAssertEqual(ambiguous.1.calls, 0)
    }

    func testResolverQueriesTrimmedAppAndReaderErrorsMapToCodes() {
        let denied = makeService(read: .failure(.permission))
        var deniedSession = makeSession(axService: denied.2)
        guard let deniedReply = outcomeReply(
            handleLine(&deniedSession, #"{"id":1,"op":"ax","app":"  Safari  "}"#)
        ) else { return XCTFail("expected permission reply") }
        XCTAssertEqual(jsonObject(deniedReply)["code"] as? String, "permission")
        XCTAssertEqual(denied.0.queries, ["Safari"])
        XCTAssertEqual(denied.1.lastPID, 123)
        XCTAssertEqual(denied.1.lastLimits?.maxElements, 150)

        let failed = makeService(read: .failure(.failed("boom\nline")))
        var failedSession = makeSession(axService: failed.2)
        guard let failedReply = outcomeReply(
            handleLine(&failedSession, #"{"id":2,"op":"ax","app":"Safari"}"#)
        ) else { return XCTFail("expected failed reply") }
        let failedObject = jsonObject(failedReply)
        XCTAssertEqual(failedObject["code"] as? String, "failed")
        let error = failedObject["error"] as? String ?? ""
        XCTAssertTrue(error.hasPrefix("failed: accessibility read failed: boom line"))
        XCTAssertFalse(error.contains("\n"))
    }

    func testSuccessPayloadShapeAndMonotonicCaptureIds() {
        let (_, reader, service) = makeService()
        var session = makeSession(token: "s3cret-token", axService: service)
        guard let first = outcomeReply(
            handleLine(&session, #"{"id":1,"op":"ax","app":"com.example.demo","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected ax reply") }
        let p = jsonObject(first)
        XCTAssertTrue(isJSONBool(p["ok"], true))
        XCTAssertNil(p["code"])
        XCTAssertNil(p["error"])
        XCTAssertEqual(p["capture_id"] as? String, "c1")
        XCTAssertEqual(p["table"] as? String, "t1")
        XCTAssertEqual(p["app"] as? String, "Demo App")
        XCTAssertEqual(p["bundle_id"] as? String, "com.example.demo")
        XCTAssertEqual(numberInt(p["pid"]), 123)
        XCTAssertEqual(p["frame"] as? [Int], [640, 480])
        XCTAssertTrue(isJSONBool(p["truncated"], false))
        XCTAssertEqual(numberInt(p["element_count"]), 3)
        XCTAssertEqual(p["text"] as? String, "Window: \"Main\", App: Demo App.\n1 window Main\n\t2 button Search\n\t3 text field Query, Placeholder: Search")
        let elements = p["elements"] as? [[String: Any]] ?? []
        XCTAssertEqual(elements.count, 3)
        XCTAssertEqual(elements.map { $0["n"] as? Int }, [1, 2, 3])
        XCTAssertEqual(elements[1]["role"] as? String, "button")
        XCTAssertEqual(elements[1]["title"] as? String, "Search")
        XCTAssertEqual(elements[1]["x"] as? Int, 700)
        XCTAssertEqual(elements[1]["y"] as? Int, 130)
        XCTAssertEqual(elements[1]["w"] as? Int, 68)
        XCTAssertEqual(elements[1]["h"] as? Int, 28)
        XCTAssertEqual(elements[2]["can_type"] as? Bool, true)
        XCTAssertNil(elements[1]["value"])
        XCTAssertFalse((p["text"] as? String ?? "").contains("Secure"))
        let encoded = String(data: first.encodedLine(), encoding: .utf8) ?? ""
        XCTAssertFalse(encoded.contains("s3cret-token"))
        XCTAssertEqual(reader.calls, 1)

        guard let second = outcomeReply(
            handleLine(&session, #"{"id":2,"op":"ax","app":"Demo App","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected second ax reply") }
        XCTAssertEqual(jsonObject(second)["capture_id"] as? String, "c2")
        XCTAssertEqual(jsonObject(second)["table"] as? String, "t2")

        guard let reset = outcomeReply(
            handleLine(&session, #"{"id":3,"op":"reset","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected reset") }
        XCTAssertTrue(isJSONBool(jsonObject(reset)["ok"], true))
        guard let third = outcomeReply(
            handleLine(&session, #"{"id":4,"op":"ax","app":"Demo App","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected third ax reply") }
        XCTAssertEqual(jsonObject(third)["capture_id"] as? String, "c3")
    }

    func testFrameOmittedWhenUnavailable() {
        let read = AXReadResult(
            root: AXNode(identity: 1, role: "AXApplication", children: [AXNode(identity: 2, role: "AXButton", title: "Go")]),
            windowTitle: nil,
            windowFrame: nil
        )
        let (_, _, service) = makeService(read: .success(read))
        var session = makeSession(axService: service)
        guard let reply = outcomeReply(handleLine(&session, #"{"id":1,"op":"ax","app":"Safari"}"#)) else {
            return XCTFail("expected reply")
        }
        let object = jsonObject(reply)
        XCTAssertTrue(isJSONBool(object["ok"], true))
        XCTAssertNil(object["frame"])
        XCTAssertEqual(object["text"] as? String, "App: Demo App.\n1 application\n\t2 button Go")
    }

    func testAXRequiresAuthAndFailsBeforeReading() {
        let (resolver, reader, service) = makeService()
        var session = makeSession(token: "s3cret-token", axService: service)
        guard let reply = outcomeReply(
            handleLine(&session, #"{"id":9,"op":"ax","app":"Safari"}"#)
        ) else { return XCTFail("expected auth reply") }
        let object = jsonObject(reply)
        XCTAssertTrue(isJSONBool(object["ok"], false))
        XCTAssertEqual(object["code"] as? String, "auth_failed")
        XCTAssertEqual(object["error"] as? String, "auth_failed: missing or invalid auth token")
        XCTAssertEqual(resolver.calls, 0)
        XCTAssertEqual(reader.calls, 0)
        let encoded = String(data: reply.encodedLine(), encoding: .utf8) ?? ""
        XCTAssertFalse(encoded.contains("s3cret-token"))
    }
}
