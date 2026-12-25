import Foundation

public enum AXDirectorySide: String, Equatable, Sendable {
    case left, right, top, bottom

    public static func parse(_ raw: Any?) throws -> AXDirectorySide? {
        guard let raw, !(raw is NSNull) else { return nil }
        guard let text = raw as? String else {
            throw HelperOpError.invalidArgs("direction must be a string")
        }
        guard let side = AXDirectorySide(rawValue: text.lowercased()) else {
            throw HelperOpError.invalidArgs("direction must be left, right, top or bottom")
        }
        return side
    }
}

public struct AXDirectoryWindowSelector: Equatable, Sendable {
    public let id: UInt32?
    public let title: String?

    public static func parse(_ fields: [String: Any]) throws -> AXDirectoryWindowSelector {
        var ids: [UInt32] = []
        for key in ["window_id", "window", "wid"] {
            guard let raw = fields[key], !(raw is NSNull) else { continue }
            guard let value = JSONSupport.uint32(raw) else {
                throw HelperOpError.invalidArgs("window id must be a non-negative integer")
            }
            ids.append(value)
        }
        if let first = ids.first, ids.contains(where: { $0 != first }) {
            throw HelperOpError.invalidArgs("window id fields disagree")
        }
        var title: String?
        if let raw = fields["window_title"], !(raw is NSNull) {
            guard let value = raw as? String, !value.isEmpty, value.count <= 200,
                  value.unicodeScalars.allSatisfy({
                      !CharacterSet.controlCharacters.contains($0)
                  }) else {
                throw HelperOpError.invalidArgs("window_title must be a bounded string")
            }
            title = value
        }
        return AXDirectoryWindowSelector(id: ids.first, title: title)
    }
}

public enum AXDirectoryFilter {
    public static func parseNames(_ fields: [String: Any]) throws -> [String]? {
        let hasName = fields["name"] != nil && !(fields["name"] is NSNull)
        let hasNames = fields["names"] != nil && !(fields["names"] is NSNull)
        if hasName && hasNames {
            throw HelperOpError.invalidArgs("use either name or names, not both")
        }
        if hasNames {
            guard let raw = fields["names"] as? [Any], !raw.isEmpty, raw.count <= 3 else {
                throw HelperOpError.invalidArgs("names must be an array of 1...3 strings")
            }
            return try raw.map { item in
                guard let text = item as? String else {
                    throw HelperOpError.invalidArgs("names entries must be strings")
                }
                return try AXLocalPath.validateName(text)
            }
        }
        if hasName {
            guard let text = fields["name"] as? String else {
                throw HelperOpError.invalidArgs("name must be a string")
            }
            return [try AXLocalPath.validateName(text)]
        }
        return nil
    }

    public static func parseLimit(_ fields: [String: Any]) throws -> Int {
        guard let raw = fields["limit"], !(raw is NSNull) else { return 80 }
        guard let value = JSONSupport.int(raw), value >= 1 else {
            throw HelperOpError.invalidArgs("limit must be a positive integer")
        }
        return min(value, 80)
    }

    public static func apply(
        rows: [AXDirectoryRowSnapshot],
        names: [String]?,
        side: AXDirectorySide?,
        windowFrame: AXFrame?,
        limit: Int
    ) -> (rows: [AXDirectoryRowSnapshot], truncated: Bool) {
        var out = rows
        if let names {
            let wanted = Set(names.map { $0.lowercased() })
            out = out.filter { wanted.contains($0.name.lowercased()) }
        }
        if let side {
            out = out.filter { row in
                guard let frame = row.frame, let windowFrame else { return false }
                let cx = frame.x + frame.width / 2
                let cy = frame.y + frame.height / 2
                let wx = windowFrame.x + windowFrame.width / 2
                let wy = windowFrame.y + windowFrame.height / 2
                switch side {
                case .left: return cx < wx
                case .right: return cx >= wx
                case .top: return cy < wy
                case .bottom: return cy >= wy
                }
            }
        }
        if out.count > limit {
            return (Array(out.prefix(limit)), true)
        }
        return (out, false)
    }
}
