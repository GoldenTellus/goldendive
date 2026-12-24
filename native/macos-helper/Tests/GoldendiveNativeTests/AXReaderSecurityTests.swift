import ApplicationServices
import XCTest
@testable import GoldendiveNativeCore

final class AXReaderSecurityTests: XCTestCase {
    func testIdentifierSecureFieldReadsNoPropertiesOrChildren() throws {
        let root = FakeAXElement("root")
        let secure = FakeAXElement("secure")
        let leak = FakeAXElement("leak")
        let safe = FakeAXElement("safe")
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [kAXRoleAttribute: .string("AXWindow")], children: [secure, safe])
        backend.configure(secure, [
            kAXRoleAttribute: .string("AXTextField"),
            kAXIdentifierAttribute: .string("account_password"),
            kAXTitleAttribute: .string("Password")
        ], children: [leak])
        backend.configure(leak, [kAXRoleAttribute: .string("AXButton")])
        backend.configure(safe, [kAXRoleAttribute: .string("AXButton"), kAXTitleAttribute: .string("OK")])

        let result = try fakeRead(backend)
        XCTAssertEqual(result.root?.children.map(\.title), ["OK"])
        XCTAssertFalse(result.truncated)
        XCTAssertFalse(backend.hasBulkRead("secure"))
        XCTAssertEqual(
            Set(backend.recordedAttributes(for: "secure")),
            [kAXRoleAttribute, kAXSubroleAttribute, kAXIdentifierAttribute]
        )
        XCTAssertFalse(backend.recordedAttributes(for: "secure").contains(kAXChildrenAttribute))
        XCTAssertEqual(backend.readCount(for: "leak"), 0)
    }

    func testRoleSecureFieldSkipsBeforeSubroleIdentifierAndChildren() throws {
        let root = FakeAXElement("root")
        let secure = FakeAXElement("secure")
        let leak = FakeAXElement("leak")
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [kAXRoleAttribute: .string("AXWindow")], children: [secure])
        backend.configure(secure, [
            kAXRoleAttribute: .string("AXSecureTextField"),
            kAXSubroleAttribute: .string("AXSecureTextField"),
            kAXIdentifierAttribute: .string("password-field"),
            kAXTitleAttribute: .string("Secret")
        ], children: [leak])
        backend.configure(leak, [kAXRoleAttribute: .string("AXButton")])

        let result = try fakeRead(backend)
        XCTAssertEqual(result.root?.children.count, 0)
        XCTAssertFalse(result.truncated)
        XCTAssertEqual(backend.recordedAttributes(for: "secure"), [kAXRoleAttribute])
        XCTAssertFalse(backend.hasBulkRead("secure"))
        XCTAssertEqual(backend.readCount(for: "leak"), 0)
    }

    func testGateReadErrorsSkipSubtreeFailClosed() throws {
        for outcome in [AXAttributeRead.failure, AXAttributeRead.permission] {
            let root = FakeAXElement("root")
            let badSubrole = FakeAXElement("badSubrole")
            let badIdentifier = FakeAXElement("badIdentifier")
            let badRole = FakeAXElement("badRole")
            let missingRole = FakeAXElement("missingRole")
            let good = FakeAXElement("good")
            let secrets = ["secret1", "secret2", "secret3", "secret4"].map(FakeAXElement.init)
            let backend = FakeAXBackend(application: root)
            backend.configure(
                root, [kAXRoleAttribute: .string("AXWindow")],
                children: [badSubrole, badIdentifier, badRole, missingRole, good]
            )
            backend.configure(badSubrole, [
                kAXRoleAttribute: .string("AXTextField"),
                kAXSubroleAttribute: outcome
            ], children: [secrets[0]])
            backend.configure(badIdentifier, [
                kAXRoleAttribute: .string("AXTextField"),
                kAXIdentifierAttribute: outcome
            ], children: [secrets[1]])
            backend.configure(badRole, [kAXRoleAttribute: outcome], children: [secrets[2]])
            backend.configure(missingRole, [kAXTitleAttribute: .string("NoRole")], children: [secrets[3]])
            backend.configure(good, [kAXRoleAttribute: .string("AXButton"), kAXTitleAttribute: .string("Good")])
            for secret in secrets {
                backend.configure(secret, [kAXRoleAttribute: .string("AXButton"), kAXTitleAttribute: .string("Leak")])
            }

            let result = try fakeRead(backend)
            XCTAssertEqual(result.root?.children.map(\.title), ["Good"], "outcome=\(outcome)")
            XCTAssertTrue(result.truncated, "outcome=\(outcome)")
            for secret in secrets { XCTAssertEqual(backend.readCount(for: secret.name), 0) }
            XCTAssertFalse(backend.hasBulkRead("badSubrole"))
            XCTAssertFalse(backend.hasBulkRead("badIdentifier"))
            XCTAssertFalse(backend.hasBulkRead("badRole"))
            XCTAssertFalse(backend.hasBulkRead("missingRole"))
            XCTAssertTrue(backend.recordedAttributes(for: "badSubrole").contains(kAXSubroleAttribute))
            XCTAssertFalse(backend.recordedAttributes(for: "badSubrole").contains(kAXIdentifierAttribute))
            XCTAssertTrue(backend.recordedAttributes(for: "badIdentifier").contains(kAXIdentifierAttribute))
            XCTAssertFalse(backend.recordedAttributes(for: "badIdentifier").contains(kAXChildrenAttribute))
            XCTAssertEqual(backend.recordedAttributes(for: "badRole"), [kAXRoleAttribute])
            XCTAssertEqual(backend.recordedAttributes(for: "missingRole"), [kAXRoleAttribute])
        }
    }

    func testAbsentAttributesDoNotSkipLegitimateElements() throws {
        let root = FakeAXElement("root")
        let button = FakeAXElement("button")
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [kAXRoleAttribute: .string("AXWindow")], children: [button])
        backend.configure(button, [
            kAXRoleAttribute: .string("AXButton"),
            kAXSubroleAttribute: .absent,
            kAXIdentifierAttribute: .absent,
            kAXTitleAttribute: .absent,
            kAXDescriptionAttribute: .absent,
            "AXPlaceholderValue": .absent,
            kAXHelpAttribute: .absent,
            kAXEnabledAttribute: .absent,
            kAXPositionAttribute: .absent,
            kAXSizeAttribute: .absent
        ])

        let result = try fakeRead(backend)
        XCTAssertEqual(result.root?.children.count, 1)
        XCTAssertEqual(result.root?.children.first?.role, "AXButton")
        XCTAssertEqual(result.root?.children.first?.title, "")
        XCTAssertFalse(result.truncated)
        XCTAssertTrue(backend.hasBulkRead("button"))
        XCTAssertTrue(backend.recordedAttributes(for: "button").contains(kAXChildrenAttribute))
    }

    func testMessagingTimeoutSetBeforeEachElementsAttributes() throws {
        let root = FakeAXElement("root")
        let child = FakeAXElement("child")
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [kAXRoleAttribute: .string("AXWindow")], children: [child])
        backend.configure(child, [kAXRoleAttribute: .string("AXButton"), kAXTitleAttribute: .string("OK")])

        _ = try fakeRead(backend)
        for element in ["root", "child"] {
            guard let timeout = backend.events.firstIndex(of: "timeout:\(element)") else {
                return XCTFail("missing timeout for \(element)")
            }
            guard let firstRead = backend.events.firstIndex(where: {
                $0.hasPrefix("read:\(element):") || $0 == "bulk:\(element)"
            }) else { return XCTFail("missing read for \(element)") }
            XCTAssertLessThan(timeout, firstRead, element)
        }
    }

    func testPropertyErrorsAreIgnoredButChildrenFailureMarksTruncated() throws {
        let root = FakeAXElement("root")
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [
            kAXRoleAttribute: .string("AXWindow"),
            kAXTitleAttribute: .failure,
            kAXDescriptionAttribute: .failure,
            "AXPlaceholderValue": .failure,
            kAXHelpAttribute: .failure,
            kAXEnabledAttribute: .failure,
            kAXPositionAttribute: .failure,
            kAXSizeAttribute: .failure,
            kAXChildrenAttribute: .failure
        ])
        let result = try fakeRead(backend)
        XCTAssertEqual(result.root?.role, "AXWindow")
        XCTAssertEqual(result.root?.title, "")
        XCTAssertTrue(result.truncated)
        XCTAssertEqual(result.root?.children.count, 0)
    }

    func testPropertyErrorsAloneDoNotMarkTruncated() throws {
        let root = FakeAXElement("root")
        let button = FakeAXElement("button")
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [
            kAXRoleAttribute: .string("AXWindow"),
            kAXTitleAttribute: .failure,
            kAXDescriptionAttribute: .failure
        ], children: [button])
        backend.configure(button, [
            kAXRoleAttribute: .string("AXButton"),
            kAXTitleAttribute: .string("OK")
        ])
        let result = try fakeRead(backend)
        XCTAssertEqual(result.root?.children.map(\.title), ["OK"])
        XCTAssertEqual(result.root?.title, "")
        XCTAssertFalse(result.truncated)
    }
}
