import ApplicationServices
import Foundation

public enum AXReadError: Error, Equatable {
    case permission
    case failed(String)
}

public struct AXReadResult: Equatable {
    public var root: AXNode?
    public var windowTitle: String?
    public var windowFrame: AXFrame?

    public init(root: AXNode?, windowTitle: String?, windowFrame: AXFrame?) {
        self.root = root
        self.windowTitle = windowTitle
        self.windowFrame = windowFrame
    }
}

public protocol AXTreeReading {
    /// Read-only bounded AX tree for `pid`. Must never read AXValue or secure subtrees.
    func read(pid: pid_t, limits: AXTreeLimits) throws -> AXReadResult
}

/// Real read-only AX reader built on public ApplicationServices calls.
/// No AX actions, no private APIs, no prompts, no network and no AXValue reads.
public struct SystemAXTreeReader: AXTreeReading {
    fileprivate static var propertyAttributes: CFArray {
        [
            kAXTitleAttribute, kAXDescriptionAttribute, "AXPlaceholderValue",
            kAXIdentifierAttribute, kAXHelpAttribute, kAXEnabledAttribute,
            kAXPositionAttribute, kAXSizeAttribute
        ] as CFArray
    }

    public init() {}

    public func read(pid: pid_t, limits: AXTreeLimits) throws -> AXReadResult {
        let appElement = AXUIElementCreateApplication(pid)
        _ = AXUIElementSetMessagingTimeout(appElement, 0.5)
        let window = try firstWindow(appElement)
        let rootElement = window ?? appElement
        var context = WalkContext(limits: limits)
        var identities = ElementIdentitySet()
        let root = try context.readNode(rootElement, depth: 0, identity: &identities)
        let isWindow = root.map { $0.role == (kAXWindowRole as String) } ?? false
        return AXReadResult(
            root: root,
            windowTitle: isWindow ? root?.title : nil,
            windowFrame: isWindow ? root?.frame : nil
        )
    }

    private func firstWindow(_ app: AXUIElement) throws -> AXUIElement? {
        if let main = try elementAttribute(app, kAXMainWindowAttribute) {
            return main
        }
        if let focused = try elementAttribute(app, kAXFocusedWindowAttribute) {
            return focused
        }
        if let windows = try copyAttribute(app, kAXWindowsAttribute) as? [AXUIElement],
           let first = windows.first {
            return first
        }
        return nil
    }

    private func elementAttribute(_ element: AXUIElement, _ name: String) throws -> AXUIElement? {
        guard let value = try copyAttribute(element, name) else { return nil }
        guard CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        return (value as! AXUIElement)
    }

    private func copyAttribute(_ element: AXUIElement, _ name: String) throws -> AnyObject? {
        var ref: CFTypeRef?
        let error = AXUIElementCopyAttributeValue(element, name as CFString, &ref)
        if error == .apiDisabled { throw AXReadError.permission }
        guard error == .success, let ref else { return nil }
        return ref
    }
}

private struct RawProperties {
    var title = ""
    var description = ""
    var placeholder = ""
    var identifier = ""
    var help = ""
    var enabled: Bool?
    var frame: AXFrame?
}

private struct WalkContext {
    let limits: AXTreeLimits
    var visited = 0
    var nextIdentity: UInt64 = 0

    mutating func readNode(
        _ element: AXUIElement,
        depth: Int,
        identity: inout ElementIdentitySet
    ) throws -> AXNode? {
        if visited >= limits.maxVisitedNodes || depth > limits.maxDepth { return nil }
        visited += 1
        let (role, subrole) = try readRoleSubrole(element)
        guard !role.isEmpty else { return nil }
        // Skip the secure field and its whole subtree before reading any other attribute.
        if AXSecurity.isSecure(role: role, subrole: subrole) { return nil }
        guard identity.insert(element) else { return nil }
        let props = try readProperties(element)
        if AXSecurity.isSecure(role: role, subrole: subrole, identifier: props.identifier) {
            return nil
        }
        // Children are fetched only after the secure/identifier check so secure
        // subtrees are never traversed (nor even requested).
        let rawChildren = try readChildren(element)
        var children: [AXNode] = []
        let limit = min(rawChildren.count, limits.maxChildrenPerList)
        for index in 0..<limit {
            if let child = try readNode(
                rawChildren[index], depth: depth + 1, identity: &identity
            ) {
                children.append(child)
            }
        }
        nextIdentity &+= 1
        return AXNode(
            identity: nextIdentity,
            role: role,
            subrole: subrole,
            title: props.title,
            label: props.description,
            placeholder: props.placeholder,
            identifier: props.identifier,
            help: props.help,
            enabled: props.enabled,
            frame: props.frame,
            children: children
        )
    }

    private func readRoleSubrole(_ element: AXUIElement) throws -> (String, String) {
        let attributes = [kAXRoleAttribute, kAXSubroleAttribute] as CFArray
        var ref: CFArray?
        let error = AXUIElementCopyMultipleAttributeValues(element, attributes, [], &ref)
        if error == .apiDisabled { throw AXReadError.permission }
        if error == .success, let values = ref as? [AnyObject], values.count >= 2 {
            return (stringValue(values[0]), stringValue(values[1]))
        }
        return (try singleString(element, kAXRoleAttribute), try singleString(element, kAXSubroleAttribute))
    }

    private func singleString(_ element: AXUIElement, _ name: String) throws -> String {
        var ref: CFTypeRef?
        let error = AXUIElementCopyAttributeValue(element, name as CFString, &ref)
        if error == .apiDisabled { throw AXReadError.permission }
        guard error == .success, let ref else { return "" }
        return stringValue(ref)
    }

    private func readProperties(_ element: AXUIElement) throws -> RawProperties {
        var ref: CFArray?
        let error = AXUIElementCopyMultipleAttributeValues(
            element, SystemAXTreeReader.propertyAttributes, [], &ref
        )
        if error == .apiDisabled { throw AXReadError.permission }
        guard error == .success, let values = ref as? [AnyObject], values.count >= 8 else {
            return RawProperties()
        }
        var props = RawProperties()
        props.title = stringValue(values[0])
        props.description = stringValue(values[1])
        props.placeholder = stringValue(values[2])
        props.identifier = stringValue(values[3])
        props.help = stringValue(values[4])
        props.enabled = boolValue(values[5])
        props.frame = frameValue(position: values[6], size: values[7])
        return props
    }

    private func readChildren(_ element: AXUIElement) throws -> [AXUIElement] {
        var ref: CFTypeRef?
        let error = AXUIElementCopyAttributeValue(element, kAXChildrenAttribute as CFString, &ref)
        if error == .apiDisabled { throw AXReadError.permission }
        guard error == .success, let ref else { return [] }
        return (ref as? [AXUIElement]) ?? []
    }
}
