import Foundation
import XCTest
@testable import GoldendiveNativeCore

final class OpenValidationTests: XCTestCase {
    private func reply(_ session: inout HelperSession, _ line: String) -> [String: Any] {
        guard let outcome = handleLine(&session, line),
              let result = outcomeReply(outcome) else {
            XCTFail("expected reply for \(line)")
            return [:]
        }
        return jsonObject(result)
    }

    func testRefusedSchemesAndInvalidArgsNeverLaunch() {
        let backend = StubOpenBackend()
        var session = opTestSession(openBackend: backend)

        for target in [
            "file:///tmp/test", "javascript:alert(1)", "ssh://example.org", "tel:+123"
        ] {
            let out = reply(
                &session, #"{"id":1,"op":"open","target":"\#(target)"}"#
            )
            XCTAssertEqual(out["code"] as? String, "denied", target)
            let error = out["error"] as? String ?? ""
            XCTAssertTrue(error.hasPrefix("denied: open_scheme_refused:"), error)
            XCTAssertTrue(error.contains("open_scheme_refused"), error)
        }
        XCTAssertTrue(backend.openedURLs.isEmpty)
        XCTAssertTrue(backend.openedPaths.isEmpty)
        XCTAssertTrue(backend.openedApps.isEmpty)

        let long = String(repeating: "a", count: OpenTarget.maxChars + 1)
        for line in [
            #"{"id":2,"op":"open"}"#,
            #"{"id":3,"op":"open","target":""}"#,
            #"{"id":4,"op":"open","target":"   "}"#,
            #"{"id":5,"op":"open","target":42}"#,
            #"{"id":6,"op":"open","target":"https://example.org/a b"}"#,
            #"{"id":7,"op":"open","target":"https://example.org/\u0001"}"#,
            #"{"id":8,"op":"open","target":"https://"}"#,
            #"{"id":9,"op":"open","target":"\#(long)"}"#
        ] {
            let out = reply(&session, line)
            XCTAssertEqual(out["code"] as? String, "invalid_args", line)
        }
        XCTAssertTrue(backend.openedURLs.isEmpty)
        XCTAssertTrue(backend.openedPaths.isEmpty)
        XCTAssertTrue(backend.openedApps.isEmpty)

        let maxLength = String(repeating: "a", count: OpenTarget.maxChars)
        let out = reply(&session, #"{"id":10,"op":"open","target":"\#(maxLength)"}"#)
        XCTAssertEqual(out["code"] as? String, "not_found")
    }

    func testOpenRequiresAuthAndSupportsTextAlias() {
        let apps = StubRunningApps()
        apps.resolutions["Demo App"] = .found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        )
        let backend = StubOpenBackend()
        var session = opTestSession(
            apps: apps, openBackend: backend, token: "s3cret-token"
        )

        let denied = reply(&session, #"{"id":1,"op":"open","text":"Demo App"}"#)
        XCTAssertEqual(denied["code"] as? String, "auth_failed")
        XCTAssertTrue(backend.openedApps.isEmpty)

        let ok = reply(
            &session,
            #"{"id":2,"op":"open","text":"Demo App","background":true,"auth":"s3cret-token"}"#
        )
        XCTAssertTrue(isJSONBool(ok["ok"], true))
        XCTAssertEqual(ok["kind"] as? String, "app")
        XCTAssertEqual(backend.openedApps.count, 1)

        let alias = reply(
            &session,
            #"{"id":3,"op":"open","target":null,"text":"Demo App","auth":"s3cret-token"}"#
        )
        XCTAssertTrue(isJSONBool(alias["ok"], true))
        XCTAssertEqual(backend.openedApps.count, 2)
    }
}
