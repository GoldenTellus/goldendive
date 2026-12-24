import Foundation

/// Pure, testable transformation from raw AX nodes to a bounded protocol snapshot.
/// Enforces secure-field skipping, cycle/identity protection, depth/node/element caps
/// and deterministic indices/text formatting without touching TCC or the AX APIs.
public struct AXTreeBuilder {
    public static func build(
        root: AXNode?,
        appName: String,
        windowTitle: String? = nil,
        windowFrame: AXFrame? = nil,
        limits: AXTreeLimits = AXTreeLimits()
    ) -> AXSnapshot {
        var state = BuilderState(limits: limits)
        if let root { state.walk(root, depth: 0, ancestors: []) }
        let app = AXText.clean(appName, limit: limits.maxTextLength)
        let titleSource = windowTitle ?? root.map { AXRole.isWindow($0.role) ? $0.title : "" } ?? ""
        let title = AXText.clean(titleSource, limit: limits.maxTextLength)
        let frameSource = windowFrame ?? root.flatMap { AXRole.isWindow($0.role) ? $0.frame : nil }
        let frame = frameSource.map {
            AXSize(width: max(0, Int($0.width.rounded())), height: max(0, Int($0.height.rounded())))
        }
        return AXSnapshot(
            text: state.renderText(app: app, windowTitle: title),
            elements: state.elements,
            truncated: state.truncated,
            frame: frame,
            visitedNodes: state.visited
        )
    }
}

private struct Ancestor {
    let rawRole: String
    let title: String
    let label: String
    let id: String
}

private struct BuilderState {
    let limits: AXTreeLimits
    var elements: [AXElementInfo] = []
    var truncated = false
    var visited = 0
    var stop = false
    private var seenIdentities = Set<UInt64>()

    init(limits: AXTreeLimits) {
        self.limits = limits
    }

    mutating func walk(_ node: AXNode, depth: Int, ancestors: [Ancestor]) {
        if stop { return }
        if visited >= limits.maxVisitedNodes {
            truncated = true
            stop = true
            return
        }
        visited += 1
        // Hard security boundary: never emit a secure/password field or descend into it.
        if AXSecurity.isSecure(role: node.role, subrole: node.subrole, identifier: node.identifier) {
            return
        }
        if node.identity != 0 {
            guard seenIdentities.insert(node.identity).inserted else { return }
        }
        if depth > limits.maxDepth {
            truncated = true
            return
        }
        guard elements.count < limits.maxElements else {
            truncated = true
            stop = true
            return
        }
        elements.append(makeElement(node, depth: depth, ancestors: ancestors))

        let childCount = node.children.count
        let childLimit = min(childCount, limits.maxChildrenPerList)
        if childLimit < childCount { truncated = true }
        guard childLimit > 0 else { return }
        let selfAncestor = Ancestor(
            rawRole: node.role,
            title: node.title,
            label: node.label,
            id: node.identifier
        )
        for index in 0..<childLimit {
            if stop { break }
            walk(node.children[index], depth: depth + 1, ancestors: ancestors + [selfAncestor])
        }
    }

    private func makeElement(_ node: AXNode, depth: Int, ancestors: [Ancestor]) -> AXElementInfo {
        let limit = limits.maxTextLength
        let title = AXText.clean(node.title, limit: limit)
        let label = AXText.clean(node.label, limit: limit)
        let placeholder = AXText.clean(node.placeholder, limit: limit)
        let id = AXText.clean(node.identifier, limit: limit)
        let help = AXText.clean(node.help, limit: limit)
        let frame = node.frame ?? AXFrame(x: 0, y: 0, width: 0, height: 0)
        let named = !title.isEmpty || !label.isEmpty
        let ancestor = named ? nil : nearestAncestorName(ancestors)
        let dialog = dialogText(ancestors)
        let layer = ancestors.reversed().compactMap { AXRole.layer(for: $0.rawRole) }.first
        let rawRole = AXText.clean(node.role, limit: limit)
        let role = AXText.clean(AXRole.humanize(rawRole), limit: limit)
        let canType = AXRole.isEditable(rawRole, subrole: node.subrole) && node.enabled != false
        return AXElementInfo(
            n: elements.count + 1,
            role: role,
            title: title.isEmpty ? nil : title,
            label: label.isEmpty ? nil : label,
            placeholder: placeholder.isEmpty ? nil : placeholder,
            id: id.isEmpty ? nil : id,
            help: help.isEmpty ? nil : help,
            enabled: node.enabled,
            canType: canType,
            ancestor: ancestor,
            dialog: dialog,
            layer: layer,
            x: Int(frame.x.rounded()),
            y: Int(frame.y.rounded()),
            w: Int(frame.width.rounded()),
            h: Int(frame.height.rounded()),
            depth: depth
        )
    }

    private func nearestAncestorName(_ ancestors: [Ancestor]) -> String? {
        for ancestor in ancestors.reversed() where !AXRole.isWindow(ancestor.rawRole) {
            let name = firstNonEmpty([ancestor.title, ancestor.label, ancestor.id])
            if !name.isEmpty { return AXText.clean(name, limit: min(120, limits.maxTextLength)) }
        }
        return nil
    }

    private func dialogText(_ ancestors: [Ancestor]) -> String? {
        for ancestor in ancestors.reversed() where AXRole.isDialog(ancestor.rawRole) {
            let parts = [ancestor.title, ancestor.label]
                .map { AXText.clean($0, limit: limits.maxTextLength) }
                .filter { !$0.isEmpty }
            if !parts.isEmpty {
                return AXText.clean(parts.joined(separator: " — "), limit: limits.maxTextLength)
            }
        }
        return nil
    }

    private func firstNonEmpty(_ values: [String]) -> String {
        for value in values where !value.isEmpty { return value }
        return ""
    }

    func renderText(app: String, windowTitle: String) -> String {
        var lines: [String] = []
        if windowTitle.isEmpty {
            lines.append("App: \(app.isEmpty ? "unknown" : app).")
        } else {
            lines.append("Window: \"\(windowTitle)\", App: \(app.isEmpty ? "unknown" : app).")
        }
        for element in elements {
            var line = String(repeating: "\t", count: element.depth) + "\(element.n) \(element.role)"
            if element.enabled == false { line += " (disabled)" }
            if let title = element.title { line += " \(title)" }
            var attrs: [String] = []
            if let label = element.label, label != element.title {
                attrs.append("Description: \(label)")
            }
            if let placeholder = element.placeholder, placeholder != element.title {
                attrs.append("Placeholder: \(placeholder)")
            }
            if let help = element.help { attrs.append("Help: \(help)") }
            if let id = element.id, id != element.title { attrs.append("ID: \(id)") }
            if let layer = element.layer { attrs.append("Layer: \(layer)") }
            if let dialog = element.dialog { attrs.append("Dialog: \(dialog)") }
            if let ancestor = element.ancestor { attrs.append("Ancestor: \(ancestor)") }
            if !attrs.isEmpty { line += ", " + attrs.joined(separator: ", ") }
            lines.append(line)
        }
        return lines.joined(separator: "\n")
    }
}
