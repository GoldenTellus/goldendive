import ApplicationServices
import CoreGraphics
import XCTest
@testable import GoldendiveNativeCore

final class SystemSecureMaskProbeTests: XCTestCase {
    private func makeProbe(
        _ backend: FakeAXBackend, limits: SecureMaskLimits = SecureMaskLimits(),
        trusted: Bool = true, secureInput: Bool = false, frontmost: pid_t? = 42
    ) -> SystemSecureMaskProbe {
        SystemSecureMaskProbe(
            backend: backend, limits: limits,
            accessibilityTrusted: { trusted }, secureEventInput: { secureInput },
            frontmostPID: { frontmost }
        )
    }

    private func request(target: pid_t? = 123) -> SecureMaskRequest {
        SecureMaskRequest(targetPID: target, kind: target == nil ? .display : .window)
    }

    func testFocusedSecureFieldReturnsBoundsWithoutReadingValueOrChildren() {
        let app = FakeAXElement("app")
        let focused = FakeAXElement("focused")
        let leak = FakeAXElement("leak")
        let backend = FakeAXBackend(application: app)
        backend.configure(app, [kAXFocusedUIElementAttribute: .value(focused)])
        backend.configure(focused, [
            kAXRoleAttribute: .string("AXSecureTextField"),
            kAXSubroleAttribute: .string("AXSecureTextField"),
            kAXIdentifierAttribute: .string("password-field"),
            kAXPositionAttribute: axPoint(CGPoint(x: 10, y: 30)),
            kAXSizeAttribute: axSize(CGSize(width: 120, height: 24))
        ], children: [leak])
        backend.configure(leak, [kAXRoleAttribute: .string("AXButton")])

        let decision = makeProbe(backend).evaluate(request())
        XCTAssertEqual(decision, .mask([CGRect(x: 10, y: 30, width: 120, height: 24)]))
        XCTAssertEqual(backend.applicationPIDs, [123])
        let attrs = backend.recordedAttributes(for: "focused")
        XCTAssertTrue(attrs.contains(kAXPositionAttribute))
        XCTAssertTrue(attrs.contains(kAXSizeAttribute))
        XCTAssertFalse(attrs.contains(kAXValueAttribute))
        XCTAssertFalse(attrs.contains(kAXChildrenAttribute))
        XCTAssertEqual(backend.readCount(for: "leak"), 0)
    }

    func testSecurePatternByRoleSubroleOrIdentifierMasks() {
        for attrs in [
            [kAXRoleAttribute: AXAttributeRead.string("AXSecureTextField")],
            [kAXRoleAttribute: AXAttributeRead.string("AXTextField"),
             kAXSubroleAttribute: AXAttributeRead.string("AXSecureTextField")],
            [kAXRoleAttribute: AXAttributeRead.string("AXTextField"),
             kAXIdentifierAttribute: AXAttributeRead.string("account_password")]
        ] {
            var configured = attrs
            configured[kAXPositionAttribute] = axPoint(CGPoint(x: 1, y: 2))
            configured[kAXSizeAttribute] = axSize(CGSize(width: 30, height: 40))
            let result = secureDecision(configured)
            XCTAssertEqual(result, .mask([CGRect(x: 1, y: 2, width: 30, height: 40)]))
        }
    }

    private func secureDecision(_ attrs: [String: AXAttributeRead]) -> SecureMaskDecision {
        let app = FakeAXElement("app")
        let focused = FakeAXElement("focused")
        let backend = FakeAXBackend(application: app)
        backend.configure(app, [kAXFocusedUIElementAttribute: .value(focused)])
        backend.configure(focused, attrs)
        return makeProbe(backend).evaluate(request())
    }

    func testSecureFieldWithoutBoundsWithholds() {
        let missing = secureDecision([kAXRoleAttribute: .string("AXSecureTextField")])
        XCTAssertNotNil(missing.withheldReason)
        XCTAssertTrue(missing.withheldReason?.contains("bounds") ?? false)

        let badSize = secureDecision([
            kAXRoleAttribute: .string("AXSecureTextField"),
            kAXPositionAttribute: axPoint(CGPoint(x: 1, y: 2)),
            kAXSizeAttribute: axSize(CGSize(width: 0, height: 10))
        ])
        XCTAssertNotNil(badSize.withheldReason)
        XCTAssertTrue(badSize.withheldReason?.contains("bounds") ?? false)
    }

    func testWebAreaSecureChildMasksAndMissingBoundsWithholds() {
        let app = FakeAXElement("app")
        let web = FakeAXElement("web")
        let secure = FakeAXElement("secure")
        let button = FakeAXElement("button")
        let backend = FakeAXBackend(application: app)
        backend.configure(app, [kAXFocusedUIElementAttribute: .value(web)])
        backend.configure(web, [kAXRoleAttribute: .string("AXWebArea")], children: [button, secure])
        backend.configure(button, [kAXRoleAttribute: .string("AXButton")])
        backend.configure(secure, [
            kAXRoleAttribute: .string("AXSecureTextField"),
            kAXPositionAttribute: axPoint(CGPoint(x: 20, y: 40)),
            kAXSizeAttribute: axSize(CGSize(width: 200, height: 30))
        ])
        let probe = makeProbe(backend)
        XCTAssertEqual(
            probe.evaluate(request()),
            .mask([CGRect(x: 20, y: 40, width: 200, height: 30)])
        )

        backend.setOverride(secure, kAXPositionAttribute, .absent)
        let decision = probe.evaluate(request())
        XCTAssertNotNil(decision.withheldReason)
        XCTAssertTrue(decision.withheldReason?.contains("web/iframe") ?? false)
        XCTAssertTrue(decision.withheldReason?.contains("bounds") ?? false)
    }

    func testElementAndDepthBudgetExceededWithholds() {
        let app = FakeAXElement("app")
        let web = FakeAXElement("web")
        let a = FakeAXElement("a")
        let b = FakeAXElement("b")
        let backend = FakeAXBackend(application: app)
        backend.configure(app, [kAXFocusedUIElementAttribute: .value(web)])
        backend.configure(web, [kAXRoleAttribute: .string("AXWebArea")], children: [a, b])
        backend.configure(a, [kAXRoleAttribute: .string("AXGroup")])
        backend.configure(b, [kAXRoleAttribute: .string("AXGroup")])
        let limited = SecureMaskLimits(maxVisitedNodes: 400, maxDepth: 16, maxChildrenPerList: 1)
        let decision = makeProbe(backend, limits: limited).evaluate(request())
        XCTAssertNotNil(decision.withheldReason)
        XCTAssertTrue(decision.withheldReason?.contains("web/iframe") ?? false)
        XCTAssertTrue(decision.withheldReason?.contains("budget") ?? false)

        backend.configure(web, [kAXRoleAttribute: .string("AXGroup")], children: [a, b])
        let normal = makeProbe(backend, limits: limited).evaluate(request())
        XCTAssertEqual(normal.withheldReason, "element budget exceeded")

        let nodeLimited = SecureMaskLimits(maxVisitedNodes: 1)
        backend.configure(web, [kAXRoleAttribute: .string("AXWebArea")], children: [a])
        let nodeDecision = makeProbe(backend, limits: nodeLimited).evaluate(request())
        XCTAssertTrue(nodeDecision.withheldReason?.contains("web/iframe element budget") ?? false)

        let depthLimited = SecureMaskLimits(maxDepth: 0)
        let depthDecision = makeProbe(backend, limits: depthLimited).evaluate(request())
        XCTAssertTrue(depthDecision.withheldReason?.contains("web/iframe depth budget") ?? false)
    }

    func testTrustSecureInputFrontmostAndAXErrorsWithhold() {
        let app = FakeAXElement("app")
        let focused = FakeAXElement("focused")
        let backend = FakeAXBackend(application: app)
        backend.configure(app, [kAXFocusedUIElementAttribute: .value(focused)])
        backend.configure(focused, [kAXRoleAttribute: .string("AXTextField")])

        XCTAssertEqual(
            makeProbe(backend, trusted: false).evaluate(request()).withheldReason,
            "accessibility permission is not granted"
        )
        XCTAssertEqual(
            makeProbe(backend, secureInput: true).evaluate(request()).withheldReason,
            "secure event input is enabled"
        )
        XCTAssertEqual(
            makeProbe(backend, frontmost: nil).evaluate(request(target: nil)).withheldReason,
            "no focused application could be determined"
        )
        XCTAssertEqual(
            makeProbe(backend).evaluate(request(target: nil)).withheldReason, nil
        )
        XCTAssertEqual(backend.applicationPIDs.last, 42)

        backend.setOverride(app, kAXFocusedUIElementAttribute, .failure)
        XCTAssertTrue(
            makeProbe(backend).evaluate(request()).withheldReason?.contains("focused element") ?? false
        )
        backend.setOverride(app, kAXFocusedUIElementAttribute, .absent)
        XCTAssertEqual(makeProbe(backend).evaluate(request()), .clear)
        backend.setOverride(app, kAXFocusedUIElementAttribute, .permission)
        XCTAssertTrue(
            makeProbe(backend).evaluate(request()).withheldReason?.contains("accessibility") ?? false
        )
        backend.setOverride(app, kAXFocusedUIElementAttribute, .value(focused))
        backend.setOverride(focused, kAXRoleAttribute, .failure)
        XCTAssertTrue(
            makeProbe(backend).evaluate(request()).withheldReason?.contains("failed to read") ?? false
        )
        backend.setOverride(focused, kAXRoleAttribute, .permission)
        XCTAssertTrue(
            makeProbe(backend).evaluate(request()).withheldReason?.contains("accessibility") ?? false
        )
        backend.setOverride(focused, kAXRoleAttribute, .string("AXTextField"))
        backend.setOverride(focused, kAXChildrenAttribute, .failure)
        XCTAssertTrue(
            makeProbe(backend).evaluate(request()).withheldReason?.contains("children") ?? false
        )
    }

    func testNormalFocusedFieldClearsWithoutReadingValue() {
        let app = FakeAXElement("app")
        let focused = FakeAXElement("focused")
        let backend = FakeAXBackend(application: app)
        backend.configure(app, [kAXFocusedUIElementAttribute: .value(focused)])
        backend.configure(focused, [
            kAXRoleAttribute: .string("AXTextField"),
            kAXValueAttribute: .string("secret")
        ])
        XCTAssertEqual(makeProbe(backend).evaluate(request()), .clear)
        let attrs = backend.recordedAttributes(for: "focused")
        XCTAssertFalse(attrs.contains(kAXValueAttribute))
    }
}
