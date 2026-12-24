import ApplicationServices
import Foundation

struct WalkContext {
    static let propertyNames: [String] = [
        kAXTitleAttribute, kAXDescriptionAttribute, "AXPlaceholderValue",
        kAXHelpAttribute, kAXEnabledAttribute, kAXPositionAttribute, kAXSizeAttribute
    ]

    let backend: AXReadingBackend
    let limits: AXTreeLimits
    let messagingTimeout: Float
    var visited = 0
    var nextIdentity: UInt64 = 0
    var truncated = false

    mutating func readNode(
        _ element: AnyObject,
        depth: Int,
        identity: inout ElementIdentitySet
    ) -> AXNode? {
        if visited >= limits.maxVisitedNodes {
            truncated = true
            return nil
        }
        if depth > limits.maxDepth {
            truncated = true
            return nil
        }
        visited += 1
        backend.setMessagingTimeout(element, seconds: messagingTimeout)
        guard let gate = readSecurityGate(element) else { return nil }
        if AXSecurity.isSecure(
            role: gate.role, subrole: gate.subrole, identifier: gate.identifier
        ) {
            return nil
        }
        guard identity.insert(element) else { return nil }
        let props = readProperties(element)
        let rawChildren = readChildren(element)
        let limit = min(rawChildren.count, limits.maxChildrenPerList)
        if limit < rawChildren.count { truncated = true }
        var children: [AXNode] = []
        for index in 0..<limit {
            if let child = readNode(
                rawChildren[index], depth: depth + 1, identity: &identity
            ) {
                children.append(child)
            }
        }
        nextIdentity &+= 1
        return AXNode(
            identity: nextIdentity,
            role: gate.role,
            subrole: gate.subrole,
            title: props.title,
            label: props.description,
            placeholder: props.placeholder,
            identifier: gate.identifier,
            help: props.help,
            enabled: props.enabled,
            frame: props.frame,
            children: children
        )
    }

    /// Initial fail-closed gate. Reads ONLY role/subrole/identifier before any
    /// other attribute or children. Missing/empty/error role -> skip fail-closed.
    /// `attributeUnsupported`/`noValue` become `.absent` in the backend; every
    /// other error skips this node and its subtree and marks `truncated`.
    private mutating func readSecurityGate(_ element: AnyObject) -> SecurityGate? {
        let rawRole: String
        switch backend.readAttribute(element, kAXRoleAttribute) {
        case .value(let value):
            guard let role = value as? String, !role.isEmpty else {
                truncated = true
                return nil
            }
            rawRole = role
        case .absent, .permission, .failure:
            truncated = true
            return nil
        }
        if AXSecurity.isSecure(role: rawRole) { return nil }
        let role = AXText.clean(rawRole, limit: limits.maxTextLength)
        guard !role.isEmpty else {
            truncated = true
            return nil
        }
        guard let rawSubrole = readGateString(element, kAXSubroleAttribute) else {
            return nil
        }
        if AXSecurity.isSecure(role: rawRole, subrole: rawSubrole) { return nil }
        guard let rawIdentifier = readGateString(element, kAXIdentifierAttribute) else {
            return nil
        }
        if AXSecurity.isSecure(
            role: rawRole, subrole: rawSubrole, identifier: rawIdentifier
        ) {
            return nil
        }
        return SecurityGate(
            role: role,
            subrole: AXText.clean(rawSubrole, limit: limits.maxTextLength),
            identifier: AXText.clean(rawIdentifier, limit: limits.maxTextLength)
        )
    }

    private mutating func readGateString(_ element: AnyObject, _ name: String) -> String? {
        switch backend.readAttribute(element, name) {
        case .value(let value):
            guard let string = value as? String else {
                truncated = true
                return nil
            }
            return string
        case .absent:
            return ""
        case .permission, .failure:
            truncated = true
            return nil
        }
    }

    /// Only called after the security gate passed.
    private mutating func readProperties(_ element: AnyObject) -> RawProperties {
        let names = WalkContext.propertyNames
        var outcomes = backend.readAttributes(element, names)
        if outcomes.count < names.count {
            truncated = true
            outcomes.append(
                contentsOf: Array(repeating: .failure, count: names.count - outcomes.count)
            )
        }
        var props = RawProperties()
        props.title = stringValue(readProp(outcomes[0]))
        props.description = stringValue(readProp(outcomes[1]))
        props.placeholder = stringValue(readProp(outcomes[2]))
        props.help = stringValue(readProp(outcomes[3]))
        props.enabled = boolValue(readProp(outcomes[4]))
        let position = readProp(outcomes[5])
        let size = readProp(outcomes[6])
        props.frame = frameValue(position: position, size: size)
        return props
    }

    /// Post-gate property errors are ignored (missing optional fields); they do
    /// not drop the node and therefore do not imply truncation.
    private func readProp(_ outcome: AXAttributeRead) -> AnyObject? {
        switch outcome {
        case .value(let value):
            return value
        case .absent, .permission, .failure:
            return nil
        }
    }

    /// Children are fetched only after the gate passed and props were read.
    private mutating func readChildren(_ element: AnyObject) -> [AnyObject] {
        switch backend.readAttribute(element, kAXChildrenAttribute) {
        case .value(let value):
            guard let children = value as? [AnyObject] else {
                truncated = true
                return []
            }
            return children.filter { backend.isElement($0) }
        case .absent:
            return []
        case .permission, .failure:
            truncated = true
            return []
        }
    }
}
