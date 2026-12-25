import XCTest
@testable import GoldendiveNativeCore

final class OpsDispatchTests: XCTestCase {
    func testAllFormerlyUnimplementedOpsAreDispatched() {
        let ops = [
            "pid", "quit", "windows", "window", "element", "query", "frame", "hash",
            "act", "click", "drag", "scroll", "type", "typetarget", "key",
            "screenshot", "fullscreen", "region", "displays", "display_frame", "mirror_status"
        ]
        for (index, op) in ops.enumerated() {
            let id = index + 10
            var session = opTestSession(
                apps: StubRunningApps(),
                windows: StubWindowListing(),
                captureBackend: FakeCaptureBackend(),
                displays: StubDisplayCatalog(),
                accessibility: false,
                screenRecording: false
            )
            let line = #"{"id":\#(id),"op":"\#(op)","app":"Safari"}"#
            guard let reply = outcomeReply(handleLine(&session, line)) else {
                XCTFail("expected reply for \(op)")
                continue
            }
            let object = jsonObject(reply)
            XCTAssertEqual(numberInt(object["id"]), id, op)
            XCTAssertNotEqual(object["code"] as? String, "unimplemented", op)
            XCTAssertFalse(
                (object["error"] as? String ?? "").contains("not implemented in the native helper skeleton"),
                op
            )
        }
    }

    func testFormerlyUnimplementedOpsFailClosedOnMissingPermission() {
        let accessibilityOps: [(String, String)] = [
            ("act", #"{"id":%d,"op":"act","app":"Safari","index":1}"#),
            ("click", #"{"id":%d,"op":"click","app":"Safari","target":[1,2]}"#),
            ("drag", #"{"id":%d,"op":"drag","app":"Safari","from":[1,2],"to":[3,4]}"#),
            ("scroll", #"{"id":%d,"op":"scroll","app":"Safari","target":[1,2]}"#),
            ("type", #"{"id":%d,"op":"type","app":"Safari","text":"x"}"#),
            ("key", #"{"id":%d,"op":"key","app":"Safari","key":"a"}"#),
            ("typetarget", #"{"id":%d,"op":"typetarget","app":"Safari"}"#),
            ("element", #"{"id":%d,"op":"element","app":"Safari","index":1}"#),
            ("query", #"{"id":%d,"op":"query","app":"Safari"}"#)
        ]
        for (index, entry) in accessibilityOps.enumerated() {
            let id = index + 100
            var session = opTestSession(accessibility: false, screenRecording: false)
            let line = String(format: entry.1, id)
            let object = jsonObject(outcomeReply(handleLine(&session, line))!)
            XCTAssertEqual(object["code"] as? String, "permission", entry.0)
            XCTAssertTrue(
                (object["error"] as? String ?? "").hasPrefix("permission:"), entry.0
            )
        }
        let screenOps: [(String, String)] = [
            ("frame", #"{"id":%d,"op":"frame","app":"Safari"}"#),
            ("hash", #"{"id":%d,"op":"hash","app":"Safari"}"#),
            ("screenshot", #"{"id":%d,"op":"screenshot"}"#),
            ("fullscreen", #"{"id":%d,"op":"fullscreen"}"#),
            ("region", #"{"id":%d,"op":"region","region":[0,0,10,10]}"#),
            ("display_frame", #"{"id":%d,"op":"display_frame"}"#)
        ]
        for (index, entry) in screenOps.enumerated() {
            let id = index + 200
            var session = opTestSession(accessibility: false, screenRecording: false)
            let line = String(format: entry.1, id)
            let object = jsonObject(outcomeReply(handleLine(&session, line))!)
            XCTAssertEqual(object["code"] as? String, "permission", entry.0)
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
