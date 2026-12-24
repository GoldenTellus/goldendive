import XCTest
@testable import GoldendiveNativeCore

final class AXRoleBoundsTests: XCTestCase {
    func testRoleIsSingleLineCleanedAndCapped() {
        let longRole = "AX" + String(repeating: "A", count: 400) + "Button"
        let snapshot = AXTreeBuilder.build(
            root: AXNode(identity: 1, role: "AXWindow", title: "Main", children: [
                AXNode(identity: 2, role: longRole),
                AXNode(identity: 3, role: "AXButton\nEvil", title: "X")
            ]),
            appName: "Demo"
        )
        let roles = snapshot.elements.map(\.role)
        XCTAssertEqual(roles.count, 3)
        XCTAssertLessThanOrEqual(roles[1].count, 201)
        XCTAssertFalse(roles[1].contains("\n"))
        XCTAssertFalse(roles[2].contains("\n"))
        XCTAssertEqual(roles[2], "button evil")
        XCTAssertFalse(snapshot.text.contains("\nEvil"))
    }

    func testSecureRoleStillDetectedWithControlCharacter() {
        let snapshot = AXTreeBuilder.build(
            root: AXNode(identity: 1, role: "AXWindow", title: "Main", children: [
                AXNode(identity: 2, role: "AXSecure\nTextField", title: "Password"),
                AXNode(identity: 3, role: "AXButton", title: "OK")
            ]),
            appName: "Demo"
        )
        XCTAssertEqual(snapshot.elements.map(\.title), ["Main", "OK"])
    }
}
