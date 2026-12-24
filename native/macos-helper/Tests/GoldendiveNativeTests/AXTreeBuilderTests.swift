import XCTest
@testable import GoldendiveNativeCore

final class AXTreeBuilderTests: XCTestCase {
    func testSecureFieldsAndSubtreesAreSkipped() {
        let leakButton = AXNode(identity: 9, role: "AXButton", title: "Reveal Secret")
        let root = AXNode(
            identity: 1, role: "AXWindow", title: "Login",
            children: [
                AXNode(identity: 2, role: "AXButton", title: "Sign In"),
                AXNode(identity: 3, role: "AXSecureTextField", title: "Password", children: [leakButton]),
                AXNode(
                    identity: 4, role: "AXTextField", subrole: "AXSecureTextField",
                    title: "PIN", children: [AXNode(identity: 10, role: "AXStaticText", title: "1234")]
                ),
                AXNode(
                    identity: 5, role: "AXTextField", title: "Secret",
                    identifier: "account_password", children: [leakButton]
                ),
                AXNode(identity: 6, role: "AXTextField", title: "Email")
            ]
        )
        let snapshot = AXTreeBuilder.build(root: root, appName: "Demo")
        XCTAssertEqual(snapshot.elements.map(\.role), ["window", "button", "text field"])
        XCTAssertEqual(snapshot.elements.map(\.title), ["Login", "Sign In", "Email"])
        XCTAssertFalse(snapshot.text.contains("Reveal Secret"))
        XCTAssertFalse(snapshot.text.contains("Password"))
        XCTAssertFalse(snapshot.text.contains("1234"))
        XCTAssertFalse(snapshot.text.contains("Secret"))
        XCTAssertFalse(snapshot.text.contains("secure"))
        for element in snapshot.elements {
            XCTAssertFalse(element.jsonObject().keys.contains("value"))
        }
    }

    func testSecurityDetectionCoversRoleSubroleAndIdentifier() {
        XCTAssertTrue(AXSecurity.isSecure(role: "AXSecureTextField"))
        XCTAssertTrue(AXSecurity.isSecure(role: "AXTextField", subrole: "AXSecureTextField"))
        XCTAssertTrue(AXSecurity.isSecure(role: "AXTextField", identifier: "user_password"))
        XCTAssertTrue(AXSecurity.isSecure(role: "AXTextField", identifier: "Passcode"))
        XCTAssertFalse(AXSecurity.isSecure(role: "AXTextField", identifier: "search"))
        XCTAssertFalse(AXSecurity.isSecure(role: "AXButton"))
    }

    func testElementCapIsBoundedAndSequential() {
        let children = (0..<200).map { AXNode(identity: UInt64($0 + 2), role: "AXButton", title: "B\($0)") }
        let root = AXNode(identity: 1, role: "AXWindow", title: "Main", children: children)
        let snapshot = AXTreeBuilder.build(
            root: root, appName: "Demo", limits: AXTreeLimits(maxChildrenPerList: 300)
        )
        XCTAssertEqual(snapshot.elements.count, 150)
        XCTAssertEqual(snapshot.elements.map(\.n), Array(1...150))
        XCTAssertTrue(snapshot.truncated)
        XCTAssertEqual(snapshot.elements.last?.title, "B148")
    }

    func testDepthCapStopsTraversalAndMarksTruncated() {
        var node = AXNode(identity: 31, role: "AXButton", title: "Leaf")
        for index in stride(from: 29, through: 1, by: -1) {
            node = AXNode(identity: UInt64(index + 1), role: "AXGroup", children: [node])
        }
        let root = AXNode(identity: 1, role: "AXWindow", title: "Deep", children: [node])
        let snapshot = AXTreeBuilder.build(root: root, appName: "Demo")
        XCTAssertEqual(snapshot.elements.count, 25) // depths 0...24
        XCTAssertTrue(snapshot.truncated)
        XCTAssertEqual(snapshot.elements.last?.depth, 24)
        XCTAssertFalse(snapshot.text.contains("Leaf"))
    }

    func testVisitedNodeCapBoundsWork() {
        let children = (0..<20).map { AXNode(identity: UInt64($0 + 2), role: "AXButton", title: "B\($0)") }
        let root = AXNode(identity: 1, role: "AXWindow", title: "Main", children: children)
        let limits = AXTreeLimits(maxElements: 100, maxDepth: 24, maxVisitedNodes: 6)
        let snapshot = AXTreeBuilder.build(root: root, appName: "Demo", limits: limits)
        XCTAssertEqual(snapshot.visitedNodes, 6)
        XCTAssertEqual(snapshot.elements.count, 6)
        XCTAssertTrue(snapshot.truncated)
    }

    func testChildrenPerListCapMarksTruncated() {
        let children = (0..<5).map { AXNode(identity: UInt64($0 + 2), role: "AXButton", title: "B\($0)") }
        let root = AXNode(identity: 1, role: "AXTable", title: "Rows", children: children)
        let limits = AXTreeLimits(maxChildrenPerList: 3)
        let snapshot = AXTreeBuilder.build(root: root, appName: "Demo", limits: limits)
        XCTAssertEqual(snapshot.elements.count, 4)
        XCTAssertTrue(snapshot.truncated)
    }

    func testDuplicateIdentitiesAvoidCyclesAndSharedSubgraphs() {
        let shared = AXNode(identity: 2, role: "AXButton", title: "Shared")
        let root = AXNode(
            identity: 1, role: "AXWindow", title: "Main",
            children: [
                AXNode(identity: 1, role: "AXButton", title: "SelfRef"),
                shared,
                AXNode(identity: 3, role: "AXGroup", children: [shared])
            ]
        )
        let snapshot = AXTreeBuilder.build(root: root, appName: "Demo")
        XCTAssertEqual(snapshot.elements.map(\.role), ["window", "button", "group"])
        XCTAssertEqual(snapshot.elements.map(\.title), ["Main", "Shared", nil])
        XCTAssertEqual(snapshot.visitedNodes, 5)
        XCTAssertFalse(snapshot.truncated)
    }

    func testElementFieldsAncestorDialogLayerAndBounds() {
        let field = AXNode(
            identity: 5, role: "AXTextField", placeholder: "Search", identifier: "search-field",
            help: "Type here", enabled: false,
            frame: AXFrame(x: 10.4, y: 20.6, width: 200.2, height: 24.5)
        )
        let menuItem = AXNode(identity: 8, role: "AXMenuItem", title: "Copy")
        let dialogButton = AXNode(
            identity: 7, role: "AXButton", label: "Delete", enabled: true,
            frame: AXFrame(x: 1, y: 2, width: 3, height: 4)
        )
        let sheet = AXNode(
            identity: 6, role: "AXSheet", title: "Confirm", label: "Delete file?",
            children: [dialogButton]
        )
        let menu = AXNode(identity: 9, role: "AXMenu", children: [menuItem])
        let group = AXNode(identity: 4, role: "AXGroup", title: "Login", children: [field])
        let root = AXNode(
            identity: 1, role: "AXWindow", title: "Main",
            frame: AXFrame(x: 100.4, y: 200.6, width: 800.2, height: 600.4),
            children: [group, AXNode(identity: 10, role: "AXMenuBar", children: [menu]), sheet]
        )
        let snapshot = AXTreeBuilder.build(root: root, appName: "Demo", windowTitle: "Main")
        XCTAssertEqual(snapshot.frame, AXSize(width: 800, height: 600))
        let byTitle = Dictionary(uniqueKeysWithValues: snapshot.elements.compactMap { element in
            element.title.map { ($0, element) }
        })
        let search = snapshot.elements.first { $0.placeholder == "Search" }!
        XCTAssertEqual(search.n, 3)
        XCTAssertEqual(search.role, "text field")
        XCTAssertEqual(search.label, nil)
        XCTAssertEqual(search.id, "search-field")
        XCTAssertEqual(search.help, "Type here")
        XCTAssertEqual(search.enabled, false)
        XCTAssertEqual(search.canType, false)
        XCTAssertEqual(search.ancestor, "Login")
        XCTAssertEqual([search.x, search.y, search.w, search.h], [10, 21, 200, 25])
        XCTAssertEqual(search.depth, 2)

        let copy = byTitle["Copy"]!
        XCTAssertEqual(copy.layer, "menu")
        XCTAssertEqual(copy.depth, 3)
        let delete = snapshot.elements.first { $0.label == "Delete" }!
        XCTAssertEqual(delete.layer, "sheet")
        XCTAssertEqual(delete.dialog, "Confirm — Delete file?")
        XCTAssertEqual(delete.title, nil)
        XCTAssertEqual(delete.ancestor, nil)
        XCTAssertEqual(delete.canType, false)
        let button = snapshot.elements.first { $0.role == "menu item" && $0.title == "Copy" }!
        XCTAssertEqual(button.jsonObject()["role"] as? String, "menu item")
        XCTAssertEqual(button.jsonObject()["n"] as? Int, button.n)
        XCTAssertNil(button.jsonObject()["value"])
        XCTAssertNil(button.jsonObject()["label"])
    }

    func testTextIsDeterministicBoundedAndClean() {
        let longTitle = String(repeating: "A", count: 250) + "\nB"
        let root = AXNode(
            identity: 1, role: "AXWindow", title: "Main\nWindow",
            children: [
                AXNode(identity: 2, role: "AXButton", title: longTitle,
                       label: "Desc", identifier: "btn", help: "Help", enabled: false),
                AXNode(identity: 3, role: "AXStaticText", title: "")
            ]
        )
        let snapshot = AXTreeBuilder.build(root: root, appName: "Demo\nApp")
        XCTAssertTrue(snapshot.text.hasPrefix("Window: \"Main Window\", App: Demo App."))
        XCTAssertFalse(snapshot.text.contains("\nB"))
        let lines = snapshot.text.split(separator: "\n")
        XCTAssertEqual(lines.count, 4)
        XCTAssertEqual(lines[1], "1 window Main Window")
        XCTAssertTrue(lines[2].hasPrefix("\t2 button (disabled) AAAA"))
        XCTAssertTrue(lines[2].contains("Description: Desc"))
        XCTAssertTrue(lines[2].contains("Help: Help"))
        XCTAssertTrue(lines[2].contains("ID: btn"))
        XCTAssertGreaterThan(lines[2].count, 200)
        XCTAssertFalse(lines[2].contains("A\n"))
        XCTAssertEqual(lines[3], "\t3 static text")
    }

    func testSnapshotCanRenderWhenWindowFrameUnavailable() {
        let root = AXNode(identity: 1, role: "AXApplication", children: [AXNode(identity: 2, role: "AXButton", title: "Go")])
        let snapshot = AXTreeBuilder.build(root: root, appName: "Demo")
        XCTAssertNil(snapshot.frame)
        XCTAssertEqual(snapshot.elements.count, 2)
        XCTAssertTrue(snapshot.text.hasPrefix("App: Demo."))
        XCTAssertEqual(snapshot.elements[1].x, 0)
        XCTAssertEqual(snapshot.elements[1].w, 0)
    }
}
