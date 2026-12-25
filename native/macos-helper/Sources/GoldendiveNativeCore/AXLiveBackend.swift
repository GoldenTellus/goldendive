import ApplicationServices
import CoreGraphics
import Foundation

public enum AXLiveError: Error, Equatable {
    case permission
    case failed(String)
    case notFound(String)
}

/// One live AX element (opaque handle + bounded, already-sanitized metadata).
/// Secure elements are marked and never have their title/label/placeholder or
/// value read; traversal skips their subtrees entirely.
public struct AXLiveElement: @unchecked Sendable {
    public let handle: AnyObject
    public let role: String
    public let subrole: String
    public let identifier: String
    public let title: String
    public let label: String
    public let placeholder: String
    public let help: String
    public let enabled: Bool?
    public let frame: AXFrame?
    public let actions: [String]
    public let inMenuBar: Bool

    public init(
        handle: AnyObject, role: String, subrole: String = "", identifier: String = "",
        title: String = "", label: String = "", placeholder: String = "", help: String = "",
        enabled: Bool? = nil, frame: AXFrame? = nil, actions: [String] = [],
        inMenuBar: Bool = false
    ) {
        self.handle = handle
        self.role = role
        self.subrole = subrole
        self.identifier = identifier
        self.title = title
        self.label = label
        self.placeholder = placeholder
        self.help = help
        self.enabled = enabled
        self.frame = frame
        self.actions = actions
        self.inMenuBar = inMenuBar
    }

    public var isSecure: Bool {
        AXSecurity.isSecure(role: role, subrole: subrole, identifier: identifier)
    }

    public var humanizedRole: String { AXRole.humanize(role) }

    public var isMenuBarItem: Bool {
        inMenuBar || role == "AXMenuBarItem" || role == "AXMenuBar"
    }

    public var isEditableField: Bool {
        guard !isSecure else { return false }
        return AXRole.isEditable(role, subrole: subrole)
    }

    /// Whether this element still matches the snapshot entry at the same index.
    public func matchesSnapshot(_ snapshot: AXElementInfo) -> Bool {
        guard humanizedRole == snapshot.role else { return false }
        let frame = self.frame ?? AXFrame(x: 0, y: 0, width: 0, height: 0)
        return AXText.clean(title, limit: 200) == (snapshot.title ?? "")
            && AXText.clean(label, limit: 200) == (snapshot.label ?? "")
            && AXText.clean(placeholder, limit: 200) == (snapshot.placeholder ?? "")
            && AXText.clean(identifier, limit: 200) == (snapshot.id ?? "")
            && Int(frame.x.rounded()) == snapshot.x
            && Int(frame.y.rounded()) == snapshot.y
            && Int(frame.width.rounded()) == snapshot.w
            && Int(frame.height.rounded()) == snapshot.h
    }
}

public protocol AXLiveBackend {
    func elements(pid: pid_t, limits: AXTreeLimits) throws -> [AXLiveElement]
    func focusedElement(pid: pid_t) throws -> AXLiveElement?
    func parent(of element: AXLiveElement) -> AXLiveElement?
    func elementAtPosition(pid: pid_t, point: CGPoint) throws -> AXLiveElement?
    func actions(of element: AXLiveElement) -> [String]
    func perform(action: String, on element: AXLiveElement) throws -> Bool
    func setFocused(_ element: AXLiveElement) throws -> Bool
    func isSettable(_ element: AXLiveElement, attribute: String) -> Bool
    func setSelectedText(_ element: AXLiveElement, text: String) -> Bool
    func setValue(_ element: AXLiveElement, text: String) -> Bool
    func readValue(_ element: AXLiveElement) -> String?
    func readSelectedText(_ element: AXLiveElement) -> String?
    func roleDescription(_ element: AXLiveElement) -> String
}

public struct SystemAXLiveBackend: AXLiveBackend {
    let timeout: Float
    let maxTextLength: Int

    public init(timeout: Float = 0.5) {
        self.timeout = timeout
        self.maxTextLength = AXTreeLimits().maxTextLength
    }

    public func elements(pid: pid_t, limits: AXTreeLimits) throws -> [AXLiveElement] {
        let app = appElement(pid)
        guard let root = mainWindow(app) ?? Optional(app) else { return [] }
        var out: [AXLiveElement] = []
        var visited = 0
        var stack: [(AnyObject, Int, Bool)] = [(root, 0, false)]
        while let (element, depth, ancestorMenu) = stack.popLast() {
            if visited >= limits.maxVisitedNodes || out.count >= limits.maxElements { break }
            if depth > limits.maxDepth { continue }
            visited += 1
            AXUIElementSetMessagingTimeout(element as! AXUIElement, timeout)
            guard let rawRole = gateString(element, kAXRoleAttribute, required: true),
                  let rawSubrole = gateString(element, kAXSubroleAttribute, required: false),
                  let rawIdentifier = gateString(element, kAXIdentifierAttribute, required: false) else {
                continue
            }
            if AXSecurity.isSecure(role: rawRole, subrole: rawSubrole, identifier: rawIdentifier) {
                continue
            }
            let live = describe(
                element, role: rawRole, subrole: rawSubrole, identifier: rawIdentifier,
                inMenuBar: ancestorMenu || rawRole == "AXMenuBarItem" || rawRole == "AXMenuBar"
            )
            out.append(live)
            let children = children(of: element)
            let limit = min(children.count, limits.maxChildrenPerList)
            let childMenu = live.inMenuBar || rawRole == "AXMenuBarItem" || rawRole == "AXMenu"
            if limit > 0 {
                for child in children.prefix(limit).reversed() {
                    stack.append((child, depth + 1, childMenu))
                }
            }
        }
        return out
    }

    public func focusedElement(pid: pid_t) throws -> AXLiveElement? {
        let app = appElement(pid)
        var current: AnyObject = app
        var inWebArea = false
        for _ in 0..<2 {
            guard let raw = attribute(current, kAXFocusedUIElementAttribute),
                  CFGetTypeID(raw as CFTypeRef) == AXUIElementGetTypeID() else { return nil }
            let element = raw as AnyObject
            AXUIElementSetMessagingTimeout(element as! AXUIElement, timeout)
            guard let role = gateString(element, kAXRoleAttribute, required: true) else { return nil }
            if role == "AXWebArea", !inWebArea {
                current = element
                inWebArea = true
                continue
            }
            let subrole = gateString(element, kAXSubroleAttribute, required: false) ?? ""
            let identifier = gateString(element, kAXIdentifierAttribute, required: false) ?? ""
            if AXSecurity.isSecure(role: role, subrole: subrole, identifier: identifier) {
                return AXLiveElement(
                    handle: element, role: role, subrole: subrole, identifier: identifier
                )
            }
            return describe(element, role: role, subrole: subrole, identifier: identifier, inMenuBar: false)
        }
        return nil
    }

    public func parent(of element: AXLiveElement) -> AXLiveElement? {
        guard let raw = attribute(element.handle, kAXParentAttribute),
              CFGetTypeID(raw as CFTypeRef) == AXUIElementGetTypeID() else { return nil }
        let parent = raw as AnyObject
        guard let role = gateString(parent, kAXRoleAttribute, required: true) else { return nil }
        let subrole = gateString(parent, kAXSubroleAttribute, required: false) ?? ""
        let identifier = gateString(parent, kAXIdentifierAttribute, required: false) ?? ""
        if AXSecurity.isSecure(role: role, subrole: subrole, identifier: identifier) {
            return AXLiveElement(handle: parent, role: role, subrole: subrole, identifier: identifier)
        }
        return describe(parent, role: role, subrole: subrole, identifier: identifier, inMenuBar: false)
    }

    public func elementAtPosition(pid: pid_t, point: CGPoint) throws -> AXLiveElement? {
        let app = appElement(pid)
        var hit: AXUIElement?
        guard AXUIElementCopyElementAtPosition(
            app as! AXUIElement, Float(point.x), Float(point.y), &hit
        )
            == .success, let hit else { return nil }
        let element = hit as AnyObject
        guard let role = gateString(element, kAXRoleAttribute, required: true) else { return nil }
        let subrole = gateString(element, kAXSubroleAttribute, required: false) ?? ""
        let identifier = gateString(element, kAXIdentifierAttribute, required: false) ?? ""
        if AXSecurity.isSecure(role: role, subrole: subrole, identifier: identifier) {
            return AXLiveElement(handle: element, role: role, subrole: subrole, identifier: identifier)
        }
        return describe(element, role: role, subrole: subrole, identifier: identifier, inMenuBar: false)
    }

    public func actions(of element: AXLiveElement) -> [String] {
        if !element.actions.isEmpty { return element.actions }
        var ref: CFArray?
        guard AXUIElementCopyActionNames(element.handle as! AXUIElement, &ref) == .success,
              let names = ref as? [String] else { return [] }
        return names
    }

    public func perform(action: String, on element: AXLiveElement) throws -> Bool {
        let result = AXUIElementPerformAction(element.handle as! AXUIElement, action as CFString)
        if result == .success { return true }
        if result == .apiDisabled { throw AXLiveError.permission }
        return false
    }

    public func setFocused(_ element: AXLiveElement) throws -> Bool {
        let result = AXUIElementSetAttributeValue(
            element.handle as! AXUIElement, kAXFocusedAttribute as CFString, kCFBooleanTrue
        )
        if result == .success { return true }
        if result == .apiDisabled { throw AXLiveError.permission }
        return false
    }

    public func isSettable(_ element: AXLiveElement, attribute: String) -> Bool {
        var settable = DarwinBoolean(false)
        guard AXUIElementIsAttributeSettable(
            element.handle as! AXUIElement, attribute as CFString, &settable
        ) == .success else { return false }
        return settable.boolValue
    }

    public func setSelectedText(_ element: AXLiveElement, text: String) -> Bool {
        guard isSettable(element, attribute: kAXSelectedTextAttribute) else { return false }
        return AXUIElementSetAttributeValue(
            element.handle as! AXUIElement, kAXSelectedTextAttribute as CFString, text as CFTypeRef
        ) == .success
    }

    public func setValue(_ element: AXLiveElement, text: String) -> Bool {
        guard isSettable(element, attribute: kAXValueAttribute) else { return false }
        return AXUIElementSetAttributeValue(
            element.handle as! AXUIElement, kAXValueAttribute as CFString, text as CFTypeRef
        ) == .success
    }

    public func readValue(_ element: AXLiveElement) -> String? {
        attribute(element.handle, kAXValueAttribute) as? String
    }

    public func readSelectedText(_ element: AXLiveElement) -> String? {
        attribute(element.handle, kAXSelectedTextAttribute) as? String
    }

    public func roleDescription(_ element: AXLiveElement) -> String {
        (attribute(element.handle, kAXRoleDescriptionAttribute) as? String) ?? ""
    }
}
