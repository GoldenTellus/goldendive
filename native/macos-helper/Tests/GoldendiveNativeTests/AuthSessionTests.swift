import XCTest
@testable import GoldendiveNativeCore

final class AuthSessionTests: XCTestCase {
    func testEveryOpRequiresMatchingAuth() {
        let unauthorized: [(String, Int)] = [
            (#"{"id":1,"op":"ping"}"#, 1),
            (#"{"id":2,"op":"health","auth":"wrong"}"#, 2),
            (#"{"id":3,"op":"reset"}"#, 3),
            (#"{"id":4,"op":"ax"}"#, 4),
            (#"{"id":5,"op":"shutdown"}"#, 5),
            (#"{"id":6,"op":"bye","auth":"wrong"}"#, 6)
        ]
        for (line, expectedID) in unauthorized {
            var session = makeSession(token: "s3cret-token")
            guard let reply = outcomeReply(handleLine(&session, line)) else {
                XCTFail("expected auth failure for \(line)")
                continue
            }
            let object = jsonObject(reply)
            XCTAssertTrue(isJSONBool(object["ok"], false), line)
            XCTAssertEqual(object["code"] as? String, "auth_failed", line)
            XCTAssertEqual(numberInt(object["id"]), expectedID, line)
            XCTAssertTrue(
                (object["error"] as? String)?.hasPrefix("auth_failed:") == true,
                line
            )
            XCTAssertFalse(
                String(data: reply.encodedLine(), encoding: .utf8)?.contains("s3cret-token") ?? true,
                "token must never appear in replies"
            )
        }
    }

    func testCorrectAuthAllowsAllImplementedOps() {
        var session = makeSession(token: "s3cret-token")
        guard let ping = outcomeReply(
            handleLine(&session, #"{"id":1,"op":"ping","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected ping reply") }
        let p = jsonObject(ping)
        XCTAssertTrue(isJSONBool(p["ok"], true))
        XCTAssertTrue(isJSONBool(p["auth_required"], true))

        guard let health = outcomeReply(
            handleLine(&session, #"{"id":2,"op":"health","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected health reply") }
        XCTAssertTrue(isJSONBool(jsonObject(health)["ok"], true))

        guard let reset = outcomeReply(
            handleLine(&session, #"{"id":3,"op":"reset","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected reset reply") }
        XCTAssertTrue(isJSONBool(jsonObject(reset)["ok"], true))

        guard case .shutdown(let bye)? = handleLine(
            &session,
            #"{"id":4,"op":"bye","auth":"s3cret-token"}"#
        ) else { return XCTFail("expected authenticated shutdown") }
        XCTAssertTrue(isJSONBool(jsonObject(bye)["shutdown"], true))
    }

    func testAuthFailuresAreCountedAndClearedByAuthenticatedReset() {
        var session = makeSession(token: "s3cret-token")
        _ = handleLine(&session, #"{"id":1,"op":"ping","auth":"wrong"}"#)
        guard let reset = outcomeReply(
            handleLine(&session, #"{"id":2,"op":"reset","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected reset reply") }
        let r = jsonObject(reset)
        XCTAssertTrue(isJSONBool(r["ok"], true))
        XCTAssertEqual(numberInt(r["cleared_requests"]), 1)
        XCTAssertEqual(numberInt(r["cleared_auth_failures"]), 1)
        XCTAssertEqual(numberInt(r["reset_count"]), 1)
    }

    func testRejectedResetDoesNotClearState() {
        var session = makeSession(token: "s3cret-token")
        _ = handleLine(&session, #"{"id":1,"op":"ping","auth":"s3cret-token"}"#)
        _ = handleLine(&session, #"{"id":2,"op":"reset","auth":"wrong"}"#)
        guard let reset = outcomeReply(
            handleLine(&session, #"{"id":3,"op":"reset","auth":"s3cret-token"}"#)
        ) else { return XCTFail("expected reset reply") }
        let r = jsonObject(reset)
        XCTAssertEqual(numberInt(r["cleared_requests"]), 2)
        XCTAssertEqual(numberInt(r["cleared_auth_failures"]), 1)
    }

    func testMalformedLineIsParsedBeforeAuth() {
        var session = makeSession(token: "s3cret-token")
        guard let reply = outcomeReply(handleLine(&session, "not json")) else {
            return XCTFail("expected invalid args reply")
        }
        let object = jsonObject(reply)
        XCTAssertEqual(object["code"] as? String, "invalid_args")
        XCTAssertEqual(numberInt(object["id"]), 0)
    }

    func testWrongAuthTokenContentIsNotEchoed() {
        var session = makeSession(token: "right-token")
        guard let reply = outcomeReply(
            handleLine(&session, #"{"id":1,"op":"ping","auth":"leaky-wrong-secret"}"#)
        ) else { return XCTFail("expected reply") }
        let line = String(data: reply.encodedLine(), encoding: .utf8) ?? ""
        XCTAssertFalse(line.contains("leaky-wrong-secret"))
        XCTAssertFalse(line.contains("right-token"))
    }
}
