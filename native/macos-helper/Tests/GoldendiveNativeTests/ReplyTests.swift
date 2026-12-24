import XCTest
@testable import GoldendiveNativeCore

final class ReplyTests: XCTestCase {
    func testSuccessShapeIsFlatAndReservesEnvelopeKeys() {
        let reply = Reply.success(
            id: 5,
            payload: ["pid": 123, "ok": false, "code": "evil", "text": "hi"]
        )
        let object = jsonObject(reply)
        XCTAssertEqual(numberInt(object["id"]), 5)
        XCTAssertTrue(isJSONBool(object["ok"], true))
        XCTAssertNil(object["code"])
        XCTAssertNil(object["error"])
        XCTAssertEqual(numberInt(object["pid"]), 123)
        XCTAssertEqual(object["text"] as? String, "hi")
    }

    func testFailureShapePrefixesCodeAndError() {
        let reply = Reply.failure(id: 8, code: "unimplemented", message: "op 'ax' is not implemented")
        let object = jsonObject(reply)
        XCTAssertEqual(numberInt(object["id"]), 8)
        XCTAssertTrue(isJSONBool(object["ok"], false))
        XCTAssertEqual(object["code"] as? String, "unimplemented")
        XCTAssertEqual(object["error"] as? String, "unimplemented: op 'ax' is not implemented")
    }

    func testEncodedLineContainsNoRawNewlines() throws {
        let reply = Reply.failure(
            id: 3,
            code: "invalid_args",
            message: "line 1\nline 2 \"quoted\""
        )
        let data = reply.encodedLine()
        XCTAssertFalse(data.contains(0x0A))
        let object = try JSONSerialization.jsonObject(with: data, options: []) as? [String: Any]
        XCTAssertEqual(object?["error"] as? String, "invalid_args: line 1\nline 2 \"quoted\"")
    }

    func testEncodedLineIsSingleJSONObject() throws {
        let data = Reply.success(
            id: 1,
            payload: ["pong": true, "nested": ["a": [1, 2]]]
        ).encodedLine()
        let object = try JSONSerialization.jsonObject(with: data, options: []) as? [String: Any]
        XCTAssertEqual(object?.count, 4)
        XCTAssertTrue(isJSONBool(object?["pong"], true))
    }
}
