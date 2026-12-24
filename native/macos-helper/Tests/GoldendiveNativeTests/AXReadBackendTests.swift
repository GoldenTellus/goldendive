import ApplicationServices
import XCTest
@testable import GoldendiveNativeCore

final class AXReadBackendTests: XCTestCase {
    private func isAbsent(_ outcome: AXAttributeRead) -> Bool {
        if case .absent = outcome { return true }
        return false
    }

    private func isPermission(_ outcome: AXAttributeRead) -> Bool {
        if case .permission = outcome { return true }
        return false
    }

    private func isFailure(_ outcome: AXAttributeRead) -> Bool {
        if case .failure = outcome { return true }
        return false
    }

    func testAttributeErrorMappingIsFailClosed() {
        XCTAssertTrue(isAbsent(SystemAXBackend.errorOutcome(.attributeUnsupported)))
        XCTAssertTrue(isAbsent(SystemAXBackend.errorOutcome(.noValue)))
        XCTAssertTrue(isAbsent(SystemAXBackend.errorOutcome(.success)))
        XCTAssertTrue(isPermission(SystemAXBackend.errorOutcome(.apiDisabled)))
        for error: AXError in [
            .failure, .illegalArgument, .invalidUIElement, .cannotComplete,
            .notImplemented, .notEnoughPrecision
        ] {
            XCTAssertTrue(isFailure(SystemAXBackend.errorOutcome(error)), "\(error)")
        }
    }
}
