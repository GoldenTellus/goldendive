import ApplicationServices
import Foundation
@testable import GoldendiveNativeCore

final class FakeAXElement {
    let name: String

    init(_ name: String) {
        self.name = name
    }
}

extension AXAttributeRead {
    static func string(_ value: String) -> AXAttributeRead {
        .value(value as AnyObject)
    }

    static func bool(_ value: Bool) -> AXAttributeRead {
        .value(NSNumber(value: value))
    }
}

/// Scriptable in-memory backend for `SystemAXTreeReader` tests (no TCC/AX).
final class FakeAXBackend: AXReadingBackend {
    let application: FakeAXElement
    private var attributes: [String: [String: AXAttributeRead]] = [:]
    private var children: [String: [FakeAXElement]] = [:]
    var events: [String] = []
    var bulkCalls: [(element: String, names: [String])] = []
    var applicationPIDs: [pid_t] = []

    init(application: FakeAXElement) {
        self.application = application
    }

    func configure(
        _ element: FakeAXElement,
        _ attrs: [String: AXAttributeRead],
        children: [FakeAXElement] = []
    ) {
        attributes[element.name] = attrs
        self.children[element.name] = children
    }

    func setOverride(_ element: FakeAXElement, _ name: String, _ value: AXAttributeRead) {
        attributes[element.name, default: [:]][name] = value
    }

    func applicationElement(pid: pid_t) -> AnyObject {
        applicationPIDs.append(pid)
        return application
    }

    func setMessagingTimeout(_ element: AnyObject, seconds: Float) {
        events.append("timeout:\(elementName(element))")
    }

    func readAttribute(_ element: AnyObject, _ name: String) -> AXAttributeRead {
        let key = elementName(element)
        events.append("read:\(key):\(name)")
        if let configured = attributes[key], let value = configured[name] {
            return value
        }
        if name == kAXChildrenAttribute {
            return .value(NSArray(array: children[key] ?? []) as AnyObject)
        }
        return .absent
    }

    func readAttributes(_ element: AnyObject, _ names: [String]) -> [AXAttributeRead] {
        let key = elementName(element)
        events.append("bulk:\(key)")
        bulkCalls.append((key, names))
        let configured = attributes[key] ?? [:]
        return names.map { configured[$0] ?? .absent }
    }

    func isElement(_ value: AnyObject) -> Bool {
        value is FakeAXElement
    }

    func isEqual(_ lhs: AnyObject, _ rhs: AnyObject) -> Bool {
        ObjectIdentifier(lhs) == ObjectIdentifier(rhs)
    }

    func hash(_ element: AnyObject) -> Int {
        ObjectIdentifier(element).hashValue
    }

    func readCount(for element: String) -> Int {
        events.filter { $0.hasPrefix("read:\(element):") || $0 == "bulk:\(element)" }.count
    }

    func recordedAttributes(for element: String) -> [String] {
        events.compactMap { event in
            let prefix = "read:\(element):"
            guard event.hasPrefix(prefix) else { return nil }
            return String(event.dropFirst(prefix.count))
        }
    }

    func hasBulkRead(_ element: String) -> Bool {
        events.contains("bulk:\(element)")
    }

    private func elementName(_ element: AnyObject) -> String {
        (element as? FakeAXElement)?.name ?? "?"
    }
}

func fakeRead(
    _ backend: FakeAXBackend,
    limits: AXTreeLimits = AXTreeLimits()
) throws -> AXReadResult {
    try SystemAXTreeReader(backend: backend).read(pid: 1, limits: limits)
}

func fakeAXPayload(
    _ backend: FakeAXBackend,
    limits: AXTreeLimits = AXTreeLimits()
) throws -> [String: Any] {
    let resolved = AXResolvedApp(pid: 1, name: "Demo", bundleID: "com.example.demo")
    let resolver = StubAXResolver(.found(resolved))
    var service = AXQueryService(
        resolver: resolver,
        reader: SystemAXTreeReader(backend: backend)
    )
    let reply = service.handle(
        id: 1, fields: ["app": "com.example.demo"], accessibility: true, limits: limits
    )
    let data = try JSONSerialization.jsonObject(with: reply.encodedLine()) as? [String: Any]
    return data ?? [:]
}

func nodeCount(_ node: AXNode?) -> Int {
    guard let node else { return 0 }
    return 1 + node.children.reduce(0) { $0 + nodeCount($1) }
}
