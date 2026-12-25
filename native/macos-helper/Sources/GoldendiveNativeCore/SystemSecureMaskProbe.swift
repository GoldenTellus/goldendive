import AppKit
import ApplicationServices
import Carbon
import CoreGraphics
import Foundation

public struct SecureMaskLimits: Equatable, Sendable {
    public var maxVisitedNodes: Int
    public var maxDepth: Int
    public var maxChildrenPerList: Int
    public var messagingTimeout: Float

    public init(
        maxVisitedNodes: Int = 400,
        maxDepth: Int = 16,
        maxChildrenPerList: Int = 80,
        messagingTimeout: Float = 0.4
    ) {
        self.maxVisitedNodes = maxVisitedNodes
        self.maxDepth = maxDepth
        self.maxChildrenPerList = maxChildrenPerList
        self.messagingTimeout = messagingTimeout
    }
}

enum ProbeStepError: Error {
    case withhold(SecureMaskDecision)
}

private struct ProbeNode {
    let element: AnyObject
    let depth: Int
    let inWeb: Bool
}

/// Production secure-field probe. It checks `IsSecureEventInputEnabled()`,
/// requires accessibility trust, and bounded-traverses the focused element
/// subtree. Any AX error, missing role/bounds, or budget overflow withholds the
/// whole frame. Only role/subrole/identifier/position/size/children are read;
/// AXValue text is never read.
public struct SystemSecureMaskProbe: SecureMaskProbe {
    let backend: AXReadingBackend
    let limits: SecureMaskLimits
    let frontmostPID: () -> pid_t?
    private let accessibilityTrusted: () -> Bool
    private let secureEventInput: () -> Bool

    public init(
        backend: AXReadingBackend = SystemAXBackend(),
        limits: SecureMaskLimits = SecureMaskLimits(),
        accessibilityTrusted: @escaping () -> Bool = { AXIsProcessTrusted() },
        secureEventInput: @escaping () -> Bool = { IsSecureEventInputEnabled() },
        frontmostPID: @escaping () -> pid_t? = {
            NSWorkspace.shared.frontmostApplication?.processIdentifier
        }
    ) {
        self.backend = backend
        self.limits = limits
        self.frontmostPID = frontmostPID
        self.accessibilityTrusted = accessibilityTrusted
        self.secureEventInput = secureEventInput
    }

    public func evaluate(_ request: SecureMaskRequest) -> SecureMaskDecision {
        if secureEventInput() {
            return .withhold("secure event input is enabled")
        }
        guard accessibilityTrusted() else {
            return .withhold("accessibility permission is not granted")
        }
        let pid: pid_t
        if let target = request.targetPID {
            pid = target
        } else if let front = frontmostPID() {
            pid = front
        } else {
            return .withhold("no focused application could be determined")
        }
        return inspect(pid: pid)
    }

    private func inspect(pid: pid_t) -> SecureMaskDecision {
        let app = backend.applicationElement(pid: pid)
        backend.setMessagingTimeout(app, seconds: limits.messagingTimeout)
        let focused: AnyObject
        switch backend.readAttribute(app, kAXFocusedUIElementAttribute) {
        case .value(let value):
            guard backend.isElement(value) else {
                return .withhold("focused element is not an accessibility element")
            }
            focused = value
        case .absent:
            return .clear
        case .permission:
            return .withhold("accessibility permission is not granted")
        case .failure:
            return .withhold("failed to read focused element")
        }
        var stack = [ProbeNode(element: focused, depth: 0, inWeb: false)]
        var identity = ElementIdentitySet(backend: backend)
        var visited = 0
        var bounds: [CGRect] = []
        while let node = stack.popLast() {
            if visited >= limits.maxVisitedNodes {
                return .withhold(
                    node.inWeb ? "web/iframe element budget exceeded"
                        : "element traversal budget exceeded"
                )
            }
            if node.depth > limits.maxDepth {
                return .withhold(
                    node.inWeb ? "web/iframe depth budget exceeded"
                        : "element traversal depth exceeded"
                )
            }
            visited += 1
            backend.setMessagingTimeout(node.element, seconds: limits.messagingTimeout)
            guard identity.insert(node.element) else { continue }
            switch inspectNode(node) {
            case .success(let inspected):
                bounds.append(contentsOf: inspected.bounds)
                for child in inspected.children.reversed() {
                    stack.append(ProbeNode(
                        element: child, depth: node.depth + 1,
                        inWeb: inspected.childInWeb
                    ))
                }
            case .failure(.withhold(let decision)):
                return decision
            }
        }
        return bounds.isEmpty ? .clear : .mask(bounds)
    }

    private func inspectNode(
        _ node: ProbeNode
    ) -> Result<InspectedNode, ProbeStepError> {
        let gate: (role: String, subrole: String, identifier: String)
        switch readGate(node.element) {
        case .success(let value): gate = value
        case .failure(let error): return .failure(error)
        }
        if AXSecurity.isSecure(
            role: gate.role, subrole: gate.subrole, identifier: gate.identifier
        ) {
            switch readSecureBounds(node.element, inWeb: node.inWeb) {
            case .success(let rect):
                return .success(InspectedNode(bounds: [rect], children: [], childInWeb: node.inWeb))
            case .failure(let error):
                return .failure(error)
            }
        }
        let inWeb = node.inWeb || Self.isWebLike(
            role: gate.role, subrole: gate.subrole, identifier: gate.identifier
        )
        switch readChildren(node.element, inWeb: inWeb) {
        case .success(let children):
            return .success(InspectedNode(bounds: [], children: children, childInWeb: inWeb))
        case .failure(let error):
            return .failure(error)
        }
    }
}

private struct InspectedNode {
    let bounds: [CGRect]
    let children: [AnyObject]
    let childInWeb: Bool
}
