import Foundation

/// Global screen frame in points, as reported by AXPosition/AXSize.
public struct AXFrame: Equatable, Sendable {
    public var x: Double
    public var y: Double
    public var width: Double
    public var height: Double

    public init(x: Double, y: Double, width: Double, height: Double) {
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }
}

/// Raw AX node used between the OS reader and the pure bounded tree builder.
/// `value` is deliberately absent: the helper never reads AXValue (credential text).
public struct AXNode: Equatable, Sendable {
    public var identity: UInt64
    public var role: String
    public var subrole: String
    public var title: String
    public var label: String
    public var placeholder: String
    public var identifier: String
    public var help: String
    public var enabled: Bool?
    public var frame: AXFrame?
    public var children: [AXNode]

    public init(
        identity: UInt64 = 0,
        role: String,
        subrole: String = "",
        title: String = "",
        label: String = "",
        placeholder: String = "",
        identifier: String = "",
        help: String = "",
        enabled: Bool? = nil,
        frame: AXFrame? = nil,
        children: [AXNode] = []
    ) {
        self.identity = identity
        self.role = role
        self.subrole = subrole
        self.title = title
        self.label = label
        self.placeholder = placeholder
        self.identifier = identifier
        self.help = help
        self.enabled = enabled
        self.frame = frame
        self.children = children
    }
}

/// Hard bounds applied to every `ax` response (scope C-02 / protocol AXElements maxItems 150).
public struct AXTreeLimits: Equatable, Sendable {
    public var maxElements: Int
    public var maxDepth: Int
    public var maxVisitedNodes: Int
    public var maxChildrenPerList: Int
    public var maxTextLength: Int

    public init(
        maxElements: Int = 150,
        maxDepth: Int = 24,
        maxVisitedNodes: Int = 1200,
        maxChildrenPerList: Int = 80,
        maxTextLength: Int = 200
    ) {
        self.maxElements = maxElements
        self.maxDepth = maxDepth
        self.maxVisitedNodes = maxVisitedNodes
        self.maxChildrenPerList = maxChildrenPerList
        self.maxTextLength = maxTextLength
    }
}

/// One element of the target app, mirroring protocol AXElement fields where practical.
/// Secure fields and their subtrees are never produced; `value` is never populated.
public struct AXElementInfo: Equatable, Sendable {
    public var n: Int
    public var role: String
    public var title: String?
    public var label: String?
    public var placeholder: String?
    public var id: String?
    public var help: String?
    public var enabled: Bool?
    public var canType: Bool?
    public var ancestor: String?
    public var dialog: String?
    public var layer: String?
    public var x: Int
    public var y: Int
    public var w: Int
    public var h: Int
    /// Tree depth used only for text rendering; not serialized.
    public var depth: Int

    public init(
        n: Int, role: String, title: String? = nil, label: String? = nil,
        placeholder: String? = nil, id: String? = nil, help: String? = nil,
        enabled: Bool? = nil, canType: Bool? = nil, ancestor: String? = nil,
        dialog: String? = nil, layer: String? = nil,
        x: Int, y: Int, w: Int, h: Int, depth: Int
    ) {
        self.n = n
        self.role = role
        self.title = title
        self.label = label
        self.placeholder = placeholder
        self.id = id
        self.help = help
        self.enabled = enabled
        self.canType = canType
        self.ancestor = ancestor
        self.dialog = dialog
        self.layer = layer
        self.x = x
        self.y = y
        self.w = w
        self.h = h
        self.depth = depth
    }

    /// Serializes snake_case protocol fields; omit nil/empty optionals. No `value` key.
    public func jsonObject() -> [String: Any] {
        var out: [String: Any] = [
            "n": n,
            "role": role,
            "x": x,
            "y": y,
            "w": w,
            "h": h
        ]
        if let title, !title.isEmpty { out["title"] = title }
        if let label, !label.isEmpty { out["label"] = label }
        if let placeholder, !placeholder.isEmpty { out["placeholder"] = placeholder }
        if let id, !id.isEmpty { out["id"] = id }
        if let help, !help.isEmpty { out["help"] = help }
        if let enabled { out["enabled"] = enabled }
        if let canType { out["can_type"] = canType }
        if let ancestor, !ancestor.isEmpty { out["ancestor"] = ancestor }
        if let dialog, !dialog.isEmpty { out["dialog"] = dialog }
        if let layer, !layer.isEmpty { out["layer"] = layer }
        return out
    }
}

public struct AXSize: Equatable, Sendable {
    public var width: Int
    public var height: Int

    public init(width: Int, height: Int) {
        self.width = width
        self.height = height
    }
}

public struct AXSnapshot: Equatable, Sendable {
    public var text: String
    public var elements: [AXElementInfo]
    public var truncated: Bool
    public var frame: AXSize?
    public var visitedNodes: Int

    public init(
        text: String, elements: [AXElementInfo], truncated: Bool,
        frame: AXSize?, visitedNodes: Int
    ) {
        self.text = text
        self.elements = elements
        self.truncated = truncated
        self.frame = frame
        self.visitedNodes = visitedNodes
    }
}
