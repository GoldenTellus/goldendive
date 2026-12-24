import XCTest
@testable import GoldendiveNativeCore

final class RequestParserTests: XCTestCase {
    func testParsesRequestFields() {
        let outcome = RequestParser.parse(
            Data(#"{"id":7,"op":"ax","auth":"tok","app":"Safari","n":1}"#.utf8)
        )
        guard case .request(let request) = outcome else { return XCTFail("expected request") }
        XCTAssertEqual(request.id, 7)
        XCTAssertEqual(request.op, "ax")
        XCTAssertEqual(request.auth, "tok")
        XCTAssertEqual(request.fields["app"] as? String, "Safari")
        XCTAssertEqual(request.fields["n"] as? Int, 1)
        XCTAssertNil(request.fields["id"])
        XCTAssertNil(request.fields["op"])
        XCTAssertNil(request.fields["auth"])
    }

    func testBlankLinesAreIgnored() {
        guard case .blank = RequestParser.parse(Data("  \t\r\n".utf8)) else {
            return XCTFail("expected blank")
        }
    }

    func testMalformedAndNonObjectRepliesUseIDZero() {
        assertInvalid(Data("not json".utf8), id: 0, contains: "malformed JSON")
        assertInvalid(Data("[]".utf8), id: 0, contains: "JSON object")
        assertInvalid(Data("\"ping\"".utf8), id: 0, contains: "malformed JSON")
    }

    func testNonUTF8RepliesUseIDZero() {
        assertInvalid(Data([0xFF, 0xFE, 0x0A]), id: 0, contains: "UTF-8")
        assertInvalid(Data([0x7B, 0xC3, 0x28, 0x7D]), id: 0, contains: "UTF-8")
    }

    func testIDValidationRequiresNonNegativeInteger() {
        let bad = [
            "{}", #"{"op":"ping"}"#, #"{"id":null,"op":"ping"}"#,
            #"{"id":-1,"op":"ping"}"#, #"{"id":true,"op":"ping"}"#,
            #"{"id":"1","op":"ping"}"#, #"{"id":1.5,"op":"ping"}"#,
            #"{"id":1.0,"op":"ping"}"#
        ]
        for raw in bad {
            guard case .invalid(let reply) = RequestParser.parse(Data(raw.utf8)) else {
                XCTFail("expected invalid for \(raw)")
                continue
            }
            XCTAssertEqual(reply.id, 0, raw)
            XCTAssertFalse(reply.ok)
            XCTAssertEqual(reply.code, HelperErrorCode.invalidArgs)
            XCTAssertEqual(reply.error, "invalid_args: missing or invalid id")
        }
        guard case .request(let request) = RequestParser.parse(
            Data(#"{"id":0,"op":"ping"}"#.utf8)
        ) else { return XCTFail() }
        XCTAssertEqual(request.id, 0)
    }

    func testOpValidationPreservesID() {
        for raw in [#"{"id":9}"#, #"{"id":9,"op":42}"#, #"{"id":9,"op":""}"#] {
            guard case .invalid(let reply) = RequestParser.parse(Data(raw.utf8)) else {
                XCTFail("expected invalid for \(raw)")
                continue
            }
            XCTAssertEqual(reply.id, 9, raw)
            XCTAssertTrue(isJSONBool(jsonObject(reply)["ok"], false), raw)
            XCTAssertEqual(reply.code, HelperErrorCode.invalidArgs)
            XCTAssertTrue(reply.error?.hasPrefix("invalid_args:") == true, raw)
        }
    }

    func testNonStringAuthIsTreatedAsMissing() {
        guard case .request(let request) = RequestParser.parse(
            Data(#"{"id":1,"op":"ping","auth":123}"#.utf8)
        ) else { return XCTFail() }
        XCTAssertNil(request.auth)
    }

    private func assertInvalid(
        _ data: Data,
        id: UInt64,
        contains: String,
        file: StaticString = #filePath,
        line: UInt = #line
    ) {
        guard case .invalid(let reply) = RequestParser.parse(data) else {
            return XCTFail("expected invalid reply", file: file, line: line)
        }
        XCTAssertEqual(reply.id, id, file: file, line: line)
        XCTAssertFalse(reply.ok, file: file, line: line)
        XCTAssertEqual(reply.code, HelperErrorCode.invalidArgs, file: file, line: line)
        XCTAssertTrue(
            reply.error?.contains(contains) == true,
            "error=\(reply.error ?? "nil")",
            file: file,
            line: line
        )
    }
}
