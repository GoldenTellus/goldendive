import XCTest
@testable import GoldendiveNativeCore

final class AuthTests: XCTestCase {
    func testNoTokenSelectsDevMode() {
        let auth = HelperAuth(token: nil)
        XCTAssertFalse(auth.isRequired)
        XCTAssertTrue(auth.verify(nil))
        XCTAssertTrue(auth.verify("anything"))
        XCTAssertFalse(HelperAuth(token: "").isRequired)
    }

    func testTokenRequiresExactMatch() {
        let auth = HelperAuth(token: "s3cret-token")
        XCTAssertTrue(auth.isRequired)
        XCTAssertTrue(auth.verify("s3cret-token"))
        XCTAssertFalse(auth.verify(nil))
        XCTAssertFalse(auth.verify(""))
        XCTAssertFalse(auth.verify("s3cret-tokeN"))
        XCTAssertFalse(auth.verify("s3cret-token "))
        XCTAssertFalse(auth.verify("s3cret"))
    }

    func testUnicodeTokenComparesUTF8Bytes() {
        let auth = HelperAuth(token: "令牌🔐")
        XCTAssertTrue(auth.verify("令牌🔐"))
        XCTAssertFalse(auth.verify("令牌"))
    }

    func testEnvironmentResolutionAndEmptyValue() {
        let fromEnv = HelperAuth.fromEnvironment([HelperAuth.tokenEnvironmentKey: "env-token"])
        XCTAssertTrue(fromEnv.isRequired)
        XCTAssertTrue(fromEnv.verify("env-token"))
        XCTAssertFalse(
            HelperAuth.fromEnvironment([HelperAuth.tokenEnvironmentKey: ""]).isRequired
        )
        XCTAssertEqual(
            HelperAuth.socketTokenRequiredMessage,
            "socket mode requires GOLDENDIVE_HELPER_TOKEN; refusing unauthenticated socket"
        )
        XCTAssertFalse(HelperAuth.fromEnvironment([:]).isRequired)
    }

    func testConstantTimeEquals() {
        XCTAssertTrue(HelperAuth.constantTimeEquals([], []))
        XCTAssertTrue(HelperAuth.constantTimeEquals([1, 2, 3], [1, 2, 3]))
        XCTAssertFalse(HelperAuth.constantTimeEquals([1, 2, 3], [1, 2, 4]))
        XCTAssertFalse(HelperAuth.constantTimeEquals([1, 2], [1, 2, 3]))
        XCTAssertFalse(HelperAuth.constantTimeEquals([1, 2, 3], [1, 2]))
    }
}
