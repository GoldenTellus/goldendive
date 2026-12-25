import Foundation

public struct AXQueryFilter: Equatable, Sendable {
    public var role: String?
    public var title: String?
    public var label: String?
    public var id: String?
    public var text: String?
    public var exact: Bool

    public init(
        role: String? = nil, title: String? = nil, label: String? = nil,
        id: String? = nil, text: String? = nil, exact: Bool = false
    ) {
        self.role = role
        self.title = title
        self.label = label
        self.id = id
        self.text = text
        self.exact = exact
    }

    public var isEmpty: Bool {
        role == nil && title == nil && label == nil && id == nil && text == nil
    }

    public func matches(_ element: AXElementInfo) -> Bool {
        if let role, !matchesRole(element.role, role) { return false }
        if let title, !matchesText(element.title, title) { return false }
        if let label, !matchesText(element.label, label) { return false }
        if let id, !matchesText(element.id, id) { return false }
        if let text {
            let candidates = [element.title, element.label, element.placeholder,
                              element.help, element.id]
            guard candidates.contains(where: { matchesText($0, text) }) else { return false }
        }
        return true
    }

    private func matchesRole(_ elementRole: String, _ wanted: String) -> Bool {
        func normalize(_ value: String) -> String {
            var lower = value.lowercased()
            if lower.hasPrefix("ax") { lower.removeFirst(2) }
            return lower.replacingOccurrences(of: " ", with: "")
        }
        return normalize(elementRole) == normalize(wanted)
    }

    private func matchesText(_ candidate: String?, _ wanted: String) -> Bool {
        guard let candidate, !candidate.isEmpty else { return false }
        let left = candidate.lowercased()
        let right = wanted.lowercased()
        return exact ? left == right : left.contains(right)
    }

    public static func parse(_ fields: [String: Any]) -> AXQueryFilter? {
        func optionalString(_ key: String) -> String?? {
            guard let value = fields[key] else { return .some(nil) }
            guard let string = value as? String else { return .none }
            let trimmed = string.trimmingCharacters(in: .whitespacesAndNewlines)
            return .some(trimmed.isEmpty ? nil : trimmed)
        }
        guard let role = optionalString("role"),
              let title = optionalString("title"),
              let label = optionalString("label"),
              let id = optionalString("id"),
              let text = optionalString("text") ?? optionalString("query") else {
            return nil
        }
        var exact = false
        if let rawMatch = fields["match"] {
            guard let match = rawMatch as? String else { return nil }
            switch match.lowercased() {
            case "exact": exact = true
            case "contains", "substring": exact = false
            default: return nil
            }
        }
        if let rawExact = fields["exact"] {
            guard let value = JSONSupport.bool(rawExact) else { return nil }
            exact = value
        }
        return AXQueryFilter(
            role: role, title: title, label: label, id: id, text: text, exact: exact
        )
    }
}

extension AXQueryService {
    public mutating func handleQuery(
        id: UInt64,
        fields: [String: Any],
        accessibility: Bool,
        limits: AXTreeLimits = AXTreeLimits()
    ) -> Reply {
        guard let rawApp = fields["app"] as? String,
              !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return HelperOpError.invalidArgs("query requires a non-empty string 'app'").reply(id: id)
        }
        guard let filter = AXQueryFilter.parse(fields) else {
            return HelperOpError.invalidArgs("query filter fields must be strings").reply(id: id)
        }
        guard let rawLimit = fields["limit"] else {
            return runQuery(id: id, app: rawApp, filter: filter, limit: 50,
                            accessibility: accessibility, limits: limits)
        }
        guard let limit = JSONSupport.int(rawLimit), limit > 0 else {
            return HelperOpError.invalidArgs("limit must be a positive integer").reply(id: id)
        }
        return runQuery(id: id, app: rawApp, filter: filter, limit: min(limit, 150),
                        accessibility: accessibility, limits: limits)
    }

    private mutating func runQuery(
        id: UInt64, app rawApp: String, filter: AXQueryFilter, limit: Int,
        accessibility: Bool, limits: AXTreeLimits
    ) -> Reply {
        let query = rawApp.trimmingCharacters(in: .whitespacesAndNewlines)
        guard accessibility else {
            return HelperOpError.permission("accessibility permission is not granted").reply(id: id)
        }
        let resolved: AXResolvedApp
        switch resolver.resolve(query: query) {
        case .found(let app): resolved = app
        case .notFound:
            return HelperOpError.notFound(
                "application not found or not running: \(HelperText.sanitize(query, limit: 80))"
            ).reply(id: id)
        case .ambiguous(let count):
            return HelperOpError.ambiguous(query, count).reply(id: id)
        }
        let read: AXReadResult
        do {
            read = try reader.read(pid: resolved.pid, limits: limits)
        } catch AXReadError.permission {
            return HelperOpError.permission("accessibility permission is not granted").reply(id: id)
        } catch AXReadError.failed(let message) {
            return HelperOpError.failed(
                "accessibility read failed: \(HelperText.sanitize(message, limit: 120))"
            ).reply(id: id)
        } catch {
            return HelperOpError.failed("accessibility read failed").reply(id: id)
        }
        let appName = AXText.clean(resolved.name, limit: limits.maxTextLength)
        let snapshot = AXTreeBuilder.build(
            root: read.root, appName: appName, windowTitle: read.windowTitle,
            windowFrame: read.windowFrame, limits: limits
        )
        let matches = snapshot.elements.filter { filter.matches($0) }.prefix(limit)
        let truncated = snapshot.truncated || read.truncated
        captureSequence &+= 1
        let captureID = "c\(captureSequence)"
        let table = "t\(captureSequence)"
        captures.store(
            AXCaptureRecord(
                captureID: captureID, table: table, pid: resolved.pid, app: appName,
                bundleID: resolved.bundleID, elements: snapshot.elements, truncated: truncated
            )
        )
        var payload: [String: Any] = [
            "capture_id": captureID,
            "table": table,
            "app": appName.isEmpty ? "unknown" : appName,
            "pid": Int(resolved.pid),
            "elements": matches.map { $0.jsonObject() },
            "count": matches.count,
            "total": snapshot.elements.count,
            "truncated": truncated
        ]
        if let bundleID = resolved.bundleID { payload["bundle_id"] = bundleID }
        return Reply.success(id: id, payload: payload)
    }
}
