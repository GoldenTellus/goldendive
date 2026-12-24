import XCTest
@testable import GoldendiveNativeCore

final class AXReaderTruncationTests: XCTestCase {
    func testDepthChainMarksReaderAndPayloadTruncated() throws {
        let elements = (0..<30).map { FakeAXElement("n\($0)") }
        let backend = FakeAXBackend(application: elements[0])
        for index in elements.indices {
            let role = index == elements.count - 1 ? "AXButton" : "AXGroup"
            backend.configure(
                elements[index], [kAXRoleAttribute: .string(role)],
                children: index + 1 < elements.count ? [elements[index + 1]] : []
            )
        }
        let result = try fakeRead(backend)
        XCTAssertTrue(result.truncated)
        XCTAssertEqual(nodeCount(result.root), 25)
        let payload = try fakeAXPayload(backend)
        XCTAssertTrue(isJSONBool(payload["truncated"], true))
        XCTAssertEqual(numberInt(payload["element_count"]), 25)
    }

    func testChildrenCapMarksReaderAndPayloadTruncated() throws {
        let root = FakeAXElement("root")
        let children = (0..<200).map { FakeAXElement("c\($0)") }
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [kAXRoleAttribute: .string("AXWindow")], children: children)
        for (index, child) in children.enumerated() {
            backend.configure(child, [
                kAXRoleAttribute: .string("AXButton"),
                kAXTitleAttribute: .string("B\(index)")
            ])
        }
        let result = try fakeRead(backend)
        XCTAssertTrue(result.truncated)
        XCTAssertEqual(result.root?.children.count, 80)
        let payload = try fakeAXPayload(backend)
        XCTAssertTrue(isJSONBool(payload["truncated"], true))
        XCTAssertEqual(numberInt(payload["element_count"]), 81)
        XCTAssertEqual((payload["elements"] as? [[String: Any]])?.count, 81)
    }

    func testVisitedNodeCapMarksReaderAndPayloadTruncated() throws {
        let root = FakeAXElement("root")
        let children = (0..<20).map { FakeAXElement("c\($0)") }
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [kAXRoleAttribute: .string("AXWindow")], children: children)
        for child in children {
            backend.configure(child, [kAXRoleAttribute: .string("AXButton")])
        }
        let limits = AXTreeLimits(maxVisitedNodes: 5)
        let result = try fakeRead(backend, limits: limits)
        XCTAssertTrue(result.truncated)
        XCTAssertEqual(nodeCount(result.root), 5)
        let payload = try fakeAXPayload(backend, limits: limits)
        XCTAssertTrue(isJSONBool(payload["truncated"], true))
        XCTAssertEqual(numberInt(payload["element_count"]), 5)
    }

    func testBuilderCapAlsoSetsPayloadTruncatedWhenReaderIsFull() throws {
        let root = FakeAXElement("root")
        let children = (0..<10).map { FakeAXElement("c\($0)") }
        let backend = FakeAXBackend(application: root)
        backend.configure(root, [kAXRoleAttribute: .string("AXWindow")], children: children)
        for child in children {
            backend.configure(child, [kAXRoleAttribute: .string("AXButton")])
        }
        let limits = AXTreeLimits(maxElements: 3)
        let result = try fakeRead(backend, limits: limits)
        XCTAssertFalse(result.truncated)
        XCTAssertEqual(nodeCount(result.root), 11)
        let payload = try fakeAXPayload(backend, limits: limits)
        XCTAssertTrue(isJSONBool(payload["truncated"], true))
        XCTAssertEqual(numberInt(payload["element_count"]), 3)
    }

    func testReaderTruncatedIsOredIntoPayloadWithMockReader() throws {
        let root = AXNode(identity: 1, role: "AXWindow", title: "Main")
        let reader = StubAXReader(.success(
            AXReadResult(root: root, windowTitle: "Main", windowFrame: nil, truncated: true)
        ))
        let resolver = StubAXResolver(.found(
            AXResolvedApp(pid: 9, name: "Demo", bundleID: "com.example.demo")
        ))
        var service = AXQueryService(resolver: resolver, reader: reader)
        let reply = service.handle(
            id: 1, fields: ["app": "com.example.demo"], accessibility: true
        )
        let object = jsonObject(reply)
        XCTAssertTrue(isJSONBool(object["ok"], true))
        XCTAssertTrue(isJSONBool(object["truncated"], true))
        XCTAssertEqual(numberInt(object["element_count"]), 1)
    }
}
