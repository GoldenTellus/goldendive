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
    /// True when the reader hit depth/visited/children caps or skipped nodes
    /// because of read errors/security-gate failures (secure skips excluded).
    public var truncated: Bool

    public init(
        root: AXNode?,
        windowTitle: String?,
        windowFrame: AXFrame?,
        truncated: Bool = false
    ) {
        self.root = root
        self.windowTitle = windowTitle
        self.windowFrame = windowFrame
        self.truncated = truncated
    }
}

public protocol AXTreeReading {
    /// Read-only bounded AX tree for `pid`. Must never read AXValue or secure subtrees.
    func read(pid: pid_t, limits: AXTreeLimits) throws -> AXReadResult
}

/// Real read-only AX reader built on public ApplicationServices calls.
/// No AX actions, no private APIs, no prompts, no network and no AXValue reads.
/// Attributes are read through an injectable backend so ordering and error
/// semantics are unit-testable without TCC.
public struct SystemAXTreeReader: AXTreeReading {
    private let backend: AXReadingBackend
    private let messagingTimeout: Float

    public init(
        backend: AXReadingBackend = SystemAXBackend(),
        messagingTimeout: Float = 0.5
    ) {
        self.backend = backend
        self.messagingTimeout = messagingTimeout
    }

    public func read(pid: pid_t, limits: AXTreeLimits) throws -> AXReadResult {
        let appElement = backend.applicationElement(pid: pid)
        // Best-effort per-element timeout; also set on each element before its
        // first attribute read in WalkContext (no global wall-clock deadline).
        backend.setMessagingTimeout(appElement, seconds: messagingTimeout)
        let window = firstWindow(appElement)
        let rootElement = window ?? appElement
        var context = WalkContext(
            backend: backend,
            limits: limits,
            messagingTimeout: messagingTimeout
        )
        var identities = ElementIdentitySet(backend: backend)
        let root = context.readNode(rootElement, depth: 0, identity: &identities)
        let isWindow = root.map { $0.role == "AXWindow" } ?? false
        return AXReadResult(
            root: root,
            windowTitle: isWindow ? root?.title : nil,
            windowFrame: isWindow ? root?.frame : nil,
            truncated: context.truncated
        )
    }

    private func firstWindow(_ app: AnyObject) -> AnyObject? {
        if let main = elementAttribute(app, kAXMainWindowAttribute) {
            return main
        }
        if let focused = elementAttribute(app, kAXFocusedWindowAttribute) {
            return focused
        }
        if case .value(let value) = backend.readAttribute(app, kAXWindowsAttribute),
           let windows = value as? [AnyObject],
           let first = windows.first(where: { backend.isElement($0) }) {
            return first
        }
        return nil
    }

    private func elementAttribute(_ element: AnyObject, _ name: String) -> AnyObject? {
        guard case .value(let value) = backend.readAttribute(element, name),
              backend.isElement(value) else { return nil }
        return value
    }
}
