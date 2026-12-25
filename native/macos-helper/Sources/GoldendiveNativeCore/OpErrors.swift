import Foundation

/// Structured helper failure used by the native ops. `reply(id:)` keeps the
/// C-01 convention: `code` plus `"<code>: <message>"` text prefix.
public enum HelperOpError: Error, Equatable {
    case invalidArgs(String)
    case permission(String)
    case notFound(String)
    case ambiguous(String, Int)
    case denied(String)
    case needsFocus(String)
    case screenLocked(String)
    case stale(String)
    case failed(String)
    case unsupported(String)
    case timeout(String)
    case busy(String)

    public var code: String {
        switch self {
        case .invalidArgs: return HelperErrorCode.invalidArgs
        case .permission: return HelperErrorCode.permission
        case .notFound: return HelperErrorCode.notFound
        case .ambiguous: return HelperErrorCode.ambiguous
        case .denied: return HelperErrorCode.denied
        case .needsFocus: return HelperErrorCode.needsFocus
        case .screenLocked: return HelperErrorCode.screenLocked
        case .stale: return HelperErrorCode.stale
        case .failed: return HelperErrorCode.failed
        case .unsupported: return HelperErrorCode.unsupported
        case .timeout: return HelperErrorCode.timeout
        case .busy: return HelperErrorCode.busy
        }
    }

    public var message: String {
        switch self {
        case .invalidArgs(let message), .permission(let message), .notFound(let message),
             .denied(let message), .needsFocus(let message), .screenLocked(let message),
             .stale(let message), .failed(let message), .unsupported(let message),
             .timeout(let message), .busy(let message):
            return message
        case .ambiguous(let query, let count):
            return "multiple running applications match '\(HelperText.sanitize(query, limit: 80))' (\(count))"
        }
    }

    public func reply(id: UInt64) -> Reply {
        Reply.failure(id: id, code: code, message: HelperText.sanitize(message, limit: 300))
    }

    /// Maps app resolution outcomes (`not_found` / `ambiguous`) to helper errors.
    public static func resolveApp(_ query: String, using apps: RunningApps) throws -> AppInfo {
        switch apps.resolve(query: query) {
        case .found(let app):
            return AppInfo(pid: app.pid, name: app.name, bundleID: app.bundleID)
        case .notFound:
            throw HelperOpError.notFound(
                "application not found or not running: \(HelperText.sanitize(query, limit: 80))"
            )
        case .ambiguous(let count):
            throw HelperOpError.ambiguous(query, count)
        }
    }

    public static func requireApp(
        _ fields: [String: Any], using apps: RunningApps
    ) throws -> AppInfo {
        guard let raw = fields["app"] as? String,
              !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw HelperOpError.invalidArgs("app is required and must be a non-empty string")
        }
        let query = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return try resolveApp(query, using: apps)
    }

    public static func checkSession(_ probe: SessionProbing) throws {
        if let block = probe.current().block {
            throw HelperOpError.screenLocked(block.message)
        }
    }
}
