import XCTest
@testable import GoldendiveNativeCore

final class UnimplementedOpsTests: XCTestCase {
    func testNativeOpsReturnStructuredUnimplemented() {
        let ops = ["ax", "frame", "act", "query", "hash", "click", "screenshot"]
        for (index, op) in ops.enumerated() {
            let id = index + 10
            var session = makeSession()
            let line = #"{"id":\#(id),"op":"\#(op)","app":"Safari"}"#
            guard let reply = outcomeReply(handleLine(&session, line)) else {
                XCTFail("expected reply for \(op)")
                continue
            }
            let object = jsonObject(reply)
            XCTAssertTrue(isJSONBool(object["ok"], false), op)
            XCTAssertEqual(object["code"] as? String, "unimplemented", op)
            XCTAssertEqual(numberInt(object["id"]), id, op)
            XCTAssertEqual(
                object["error"] as? String,
                "unimplemented: op '\(op)' is not implemented in the native helper skeleton",
                op
            )
            XCTAssertNil(object["text"], op)
            XCTAssertNil(object["elements"], op)
        }
    }

    func testUnknownOpReturnsUnsupported() {
        var session = makeSession()
        guard let reply = outcomeReply(handleLine(&session, #"{"id":7,"op":"bogus"}"#)) else {
            return XCTFail("expected reply")
        }
        let object = jsonObject(reply)
        XCTAssertTrue(isJSONBool(object["ok"], false))
        XCTAssertEqual(object["code"] as? String, "unsupported")
        XCTAssertEqual(numberInt(object["id"]), 7)
        XCTAssertEqual(object["error"] as? String, "unsupported: unknown op 'bogus'")
    }

    func testUnknownOpErrorMessageIsSanitizedAndBounded() {
        var session = makeSession()
        let line = #"{"id":8,"op":"bad\nop"}"#
        guard let reply = outcomeReply(handleLine(&session, line)) else {
            return XCTFail("expected reply")
        }
        let object = jsonObject(reply)
        XCTAssertEqual(object["code"] as? String, "unsupported")
        let error = object["error"] as? String ?? ""
        XCTAssertEqual(error, "unsupported: unknown op 'bad?op'")
        XCTAssertFalse(error.contains("\n"))

        var longSession = makeSession()
        let longOp = String(repeating: "a", count: 100)
        guard let longReply = outcomeReply(
            handleLine(&longSession, #"{"id":9,"op":"\#(longOp)"}"#)
        ) else { return XCTFail("expected reply") }
        let longError = jsonObject(longReply)["error"] as? String ?? ""
        XCTAssertTrue(longError.hasSuffix("...'"))
        XCTAssertLessThan(longError.count, 120)
    }

    func testErrorReplyNeverCarriesSuccessPayloadFields() {
        var session = makeSession()
        guard let reply = outcomeReply(
            handleLine(&session, #"{"id":11,"op":"frame","width":1280}"#)
        ) else { return XCTFail("expected reply") }
        let object = jsonObject(reply)
        XCTAssertEqual(Set(object.keys), ["id", "ok", "code", "error"])
    }
}
