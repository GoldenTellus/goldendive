import XCTest
@testable import GoldendiveNativeCore

final class HelperSessionTests: XCTestCase {
    func testPingAndHealthReportStatus() {
        var session = makeSession(accessibility: true, screenRecording: false)
        guard let ping = outcomeReply(handleLine(&session, #"{"id":1,"op":"ping"}"#)) else {
            return XCTFail("expected ping reply")
        }
        let p = jsonObject(ping)
        XCTAssertTrue(isJSONBool(p["ok"], true))
        XCTAssertEqual(numberInt(p["id"]), 1)
        XCTAssertEqual(numberInt(p["pid"]), 4242)
        XCTAssertEqual(p["version"] as? String, "test-version")
        XCTAssertTrue(isJSONBool(p["pong"], true))
        XCTAssertTrue(isJSONBool(p["accessibility"], true))
        XCTAssertTrue(isJSONBool(p["screenRecording"], false))
        XCTAssertTrue(isJSONBool(p["auth_required"], false))
        XCTAssertNil(p["code"])
        XCTAssertNil(p["error"])

        var other = makeSession(accessibility: false, screenRecording: true)
        guard let health = outcomeReply(handleLine(&other, #"{"id":2,"op":"health"}"#)) else {
            return XCTFail("expected health reply")
        }
        let h = jsonObject(health)
        XCTAssertTrue(isJSONBool(h["ok"], true))
        XCTAssertEqual(numberInt(h["id"]), 2)
        XCTAssertNil(h["pong"])
        XCTAssertTrue(isJSONBool(h["accessibility"], false))
        XCTAssertTrue(isJSONBool(h["screenRecording"], true))
        XCTAssertTrue(isJSONBool(h["auth_required"], false))
    }

    func testResetClearsInMemoryCounters() {
        var session = makeSession()
        _ = handleLine(&session, #"{"id":1,"op":"ping"}"#)
        _ = handleLine(&session, #"{"id":2,"op":"health"}"#)
        guard let reset = outcomeReply(handleLine(&session, #"{"id":3,"op":"reset"}"#)) else {
            return XCTFail("expected reset reply")
        }
        let r = jsonObject(reset)
        XCTAssertTrue(isJSONBool(r["ok"], true))
        XCTAssertTrue(isJSONBool(r["reset"], true))
        XCTAssertEqual(numberInt(r["reset_count"]), 1)
        XCTAssertEqual(numberInt(r["cleared_requests"]), 2)
        XCTAssertEqual(numberInt(r["cleared_auth_failures"]), 0)

        guard let second = outcomeReply(
            handleLine(&session, #"{"id":4,"op":"reset","app":"Safari"}"#)
        ) else { return XCTFail("expected reset reply") }
        let s = jsonObject(second)
        XCTAssertTrue(isJSONBool(s["reset"], true))
        XCTAssertEqual(numberInt(s["reset_count"]), 2)
        XCTAssertEqual(numberInt(s["cleared_requests"]), 0)
    }

    func testResetRejectsNonStringApp() {
        var session = makeSession()
        guard let reply = outcomeReply(handleLine(&session, #"{"id":5,"op":"reset","app":42}"#)) else {
            return XCTFail("expected reply")
        }
        let object = jsonObject(reply)
        XCTAssertTrue(isJSONBool(object["ok"], false))
        XCTAssertEqual(object["code"] as? String, "invalid_args")
        XCTAssertEqual(numberInt(object["id"]), 5)
        XCTAssertTrue((object["error"] as? String)?.hasPrefix("invalid_args:") == true)

        guard let nullApp = outcomeReply(
            handleLine(&session, #"{"id":6,"op":"reset","app":null}"#)
        ) else { return XCTFail("expected reply") }
        XCTAssertTrue(isJSONBool(jsonObject(nullApp)["ok"], true))
    }

    func testShutdownAndByeTerminate() {
        for (requestID, op) in [(1, "shutdown"), (2, "bye")] {
            var session = makeSession()
            let outcome = handleLine(&session, #"{"id":\#(requestID),"op":"\#(op)"}"#)
            guard case .shutdown(let reply)? = outcome else {
                return XCTFail("expected shutdown for \(op)")
            }
            let object = jsonObject(reply)
            XCTAssertTrue(isJSONBool(object["ok"], true))
            XCTAssertTrue(isJSONBool(object["shutdown"], true))
            XCTAssertEqual(numberInt(object["pid"]), 4242)
            XCTAssertEqual(numberInt(object["id"]), requestID)
        }
    }

    func testBlankLineAndOversizedHandling() {
        var session = makeSession()
        XCTAssertNil(session.handleLine(Data("   \n".utf8)))
        guard case .reply(let reply) = session.handleOversizedLine() else {
            return XCTFail("expected reply")
        }
        let object = jsonObject(reply)
        XCTAssertTrue(isJSONBool(object["ok"], false))
        XCTAssertEqual(object["code"] as? String, "invalid_args")
        XCTAssertEqual(numberInt(object["id"]), 0)
        XCTAssertTrue((object["error"] as? String)?.contains("1048576") == true)
    }
}
