import Foundation

public enum AXDirectoryScope: String, Equatable, Sendable {
    case general
    case local
    case window
}

public enum AXDirectoryGesture: String, Equatable, Sendable {
    case open
    case double
    case shortcut

    public static func parse(_ raw: Any?) throws -> AXDirectoryGesture {
        guard let raw, !(raw is NSNull) else { return .open }
        guard let text = raw as? String else {
            throw HelperOpError.invalidArgs("gesture must be a string")
        }
        guard let gesture = AXDirectoryGesture(rawValue: text.trimmingCharacters(
            in: .whitespacesAndNewlines
        ).lowercased()) else {
            throw HelperOpError.invalidArgs("gesture must be open, double or shortcut")
        }
        return gesture
    }
}

public struct AXDirectoryRawRow: Equatable, Sendable {
    public let name: String
    public let kind: String
    public let path: String?
    public let frame: AXFrame?
    public let secure: Bool

    public init(
        name: String, kind: String = "folder", path: String? = nil,
        frame: AXFrame? = nil, secure: Bool = false
    ) {
        self.name = name
        self.kind = kind
        self.path = path
        self.frame = frame
        self.secure = secure
    }
}

public struct AXDirectoryWindowSnapshot: Equatable, Sendable {
    public let id: UInt32?
    public let title: String
    public let path: String?
    public let frame: AXFrame?
    public let rows: [AXDirectoryRawRow]
    public let truncated: Bool

    public init(
        id: UInt32? = nil, title: String, path: String? = nil, frame: AXFrame? = nil,
        rows: [AXDirectoryRawRow], truncated: Bool = false
    ) {
        self.id = id
        self.title = title
        self.path = path
        self.frame = frame
        self.rows = rows
        self.truncated = truncated
    }
}

/// Validated directory row (secure rows and non-local rows under local scope
/// already removed). `n` is 1-based within the validated listing.
public struct AXDirectoryRowSnapshot: Equatable, Sendable {
    public let n: Int
    public let name: String
    public let kind: String
    public let path: String?
    public let frame: AXFrame?

    public func jsonObject(token: String? = nil) -> [String: Any] {
        var out: [String: Any] = ["n": n, "name": name, "kind": kind]
        if let path { out["path"] = AXText.clean(path, limit: 400) }
        if let token { out["token"] = token }
        if let frame {
            out["x"] = Int(frame.x.rounded())
            out["y"] = Int(frame.y.rounded())
            out["w"] = Int(frame.width.rounded())
            out["h"] = Int(frame.height.rounded())
        }
        return out
    }
}

public struct AXValidatedDirectory: Equatable, Sendable {
    public let window: AXDirectoryWindowSnapshot
    public let path: String?
    public let pathScope: AXDirectoryPathScope
    public let rows: [AXDirectoryRowSnapshot]
    public let truncated: Bool
}

public struct AXDirectoryRowBinding: Equatable, Sendable {
    public let n: Int
    public let name: String
    public let kind: String
    public let path: String?

    public init(n: Int, name: String, kind: String, path: String?) {
        self.n = n
        self.name = name
        self.kind = kind
        self.path = path
    }
}

public struct AXDirectoryBinding: Equatable, Sendable {
    public let token: String
    public let captureID: String
    public let table: String
    public let scope: AXDirectoryScope
    public let app: String
    public let pid: pid_t
    public let windowID: UInt32?
    public let windowTitle: String
    public let directoryPath: String?
    public let fingerprint: String
    public let row: AXDirectoryRowBinding?
    public let rows: [AXDirectoryRowBinding]
    public let createdAt: Date
    public let expiresAt: Date
}
