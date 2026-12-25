import Foundation

public enum AXControlsBuilder {
    private static let controlRoles: Set<String> = [
        "button", "check box", "radio button", "pop up button", "menu button",
        "menu item", "text field", "text area", "search field", "combo box",
        "slider", "link", "tab", "row", "cell", "toggle", "switch", "stepper",
        "disclosure triangle", "color well", "toolbar button", "tab group",
        "incrementor", "popup button", "menu bar item"
    ]

    public static func isSecure(_ element: AXElementInfo) -> Bool {
        if element.role.lowercased().contains("secure")
            || element.role.lowercased().contains("password")
            || element.role.lowercased().contains("passcode") {
            return true
        }
        return AXSecurity.isSecure(role: element.role, identifier: element.id ?? "")
    }

    public static func isControlRole(_ role: String) -> Bool {
        let lower = role.lowercased()
        if lower.contains("secure") || lower.contains("password") || lower.contains("passcode") {
            return false
        }
        if controlRoles.contains(lower) { return true }
        return lower.hasSuffix("button") || lower.hasSuffix("field")
            || lower.hasSuffix("box") || lower.hasSuffix("slider")
    }

    public static func isVisibleControl(_ element: AXElementInfo) -> Bool {
        guard !isSecure(element) else { return false }
        guard element.w > 0, element.h > 0 else { return false }
        return isControlRole(element.role)
    }

    public static func candidates(
        elements: [AXElementInfo],
        captureID: String,
        maxCandidates: Int,
        budgetCheck: () throws -> Void
    ) throws -> (candidates: [AXControlCandidate], total: Int, truncated: Bool) {
        var found: [AXElementInfo] = []
        for element in elements {
            try budgetCheck()
            if isVisibleControl(element) { found.append(element) }
        }
        let sorted = found.sorted {
            if $0.y != $1.y { return $0.y < $1.y }
            if $0.x != $1.x { return $0.x < $1.x }
            return $0.n < $1.n
        }
        let selected = Array(sorted.prefix(maxCandidates))
        let candidates = selected.enumerated().map { offset, element in
            AXControlCandidate(
                pickID: "pick_\(captureID)-\(element.n)",
                ordinal: offset + 1,
                n: element.n,
                role: element.role,
                title: element.title,
                label: element.label,
                id: element.id,
                help: element.help,
                enabled: element.enabled,
                x: element.x, y: element.y, w: element.w, h: element.h,
                dangerous: AXDangerousIntentDetector.detect(
                    title: element.title, label: element.label, role: element.role
                )
            )
        }
        return (candidates, sorted.count, sorted.count > candidates.count)
    }

    public static func tables(
        from elements: [AXElementInfo],
        captureID: String,
        budgetCheck: () throws -> Void
    ) throws -> [AXControlsTableInfo] {
        let tableRoles: Set<String> = ["table", "outline", "grid", "browser"]
        var out: [AXControlsTableInfo] = []
        _ = captureID
        for (index, element) in elements.enumerated() where tableRoles.contains(
            element.role.lowercased()
        ) {
            try budgetCheck()
            if isSecure(element) { continue }
            let baseDepth = element.depth
            var rows: [AXControlTableRow] = []
            var headers: [String] = []
            var index2 = index + 1
            while index2 < elements.count {
                let candidate = elements[index2]
                if candidate.depth <= baseDepth { break }
                if isSecure(candidate) { index2 += 1; continue }
                let role = candidate.role.lowercased()
                if role.contains("header") {
                    if let text = firstText(candidate), headers.count < 24 {
                        headers.append(text)
                    }
                    index2 += 1
                    continue
                }
                if role == "row" {
                    let rowDepth = candidate.depth
                    var cells: [AXControlTableCell] = []
                    var cursor = index2 + 1
                    while cursor < elements.count, elements[cursor].depth > rowDepth {
                        try budgetCheck()
                        let child = elements[cursor]
                        if !isSecure(child), isCellRole(child.role), cells.count < 24 {
                            cells.append(AXControlTableCell(
                                n: child.n, role: child.role,
                                title: child.title, label: child.label
                            ))
                        }
                        cursor += 1
                    }
                    rows.append(AXControlTableRow(
                        n: candidate.n, title: candidate.title,
                        label: candidate.label, cells: cells
                    ))
                    if rows.count >= 80 { break }
                    index2 = cursor
                    continue
                }
                index2 += 1
            }
            if headers.isEmpty, let firstRow = rows.first {
                headers = firstRow.cells.compactMap { $0.title ?? $0.label }.prefix(24).map { $0 }
            }
            let columns = min(24, rows.map(\.cells.count).max() ?? headers.count)
            out.append(AXControlsTableInfo(
                n: element.n, role: element.role, title: element.title,
                label: element.label, rowCount: rows.count, columnCount: columns,
                headers: headers, rows: rows
            ))
            if out.count >= 8 { break }
        }
        return out
    }

    private static func isCellRole(_ role: String) -> Bool {
        let lower = role.lowercased()
        return lower == "cell" || lower.contains("cell") || lower == "text field"
            || lower == "static text" || lower == "link"
    }

    private static func firstText(_ element: AXElementInfo) -> String? {
        if let title = element.title, !title.isEmpty { return title }
        if let label = element.label, !label.isEmpty { return label }
        return nil
    }

}
