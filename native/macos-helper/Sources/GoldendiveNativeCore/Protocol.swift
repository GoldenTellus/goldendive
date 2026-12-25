import Foundation

/// Helper error codes from scope C-01 (plus codes used by this scaffold).
public enum HelperErrorCode {
    public static let authFailed = "auth_failed"
    public static let invalidArgs = "invalid_args"
    public static let permission = "permission"
    public static let notFound = "not_found"
    public static let ambiguous = "ambiguous"
    public static let unimplemented = "unimplemented"
    public static let unsupported = "unsupported"
    public static let failed = "failed"
    public static let needsFocus = "needs_focus"
    public static let screenLocked = "screen_locked"
    public static let timeout = "timeout"
    public static let denied = "denied"
    public static let stale = "stale"
    public static let busy = "busy"
}

/// Reply shape matching `gd-platform` `HelperReply`:
/// `{"id":N,"ok":bool,"code":...,"error":...,<payload fields flattened>}`.
public struct Reply {
    public let id: UInt64
    public let ok: Bool
    public let code: String?
    public let error: String?
    public let payload: [String: Any]

    public init(
        id: UInt64,
        ok: Bool,
        code: String? = nil,
        error: String? = nil,
        payload: [String: Any] = [:]
    ) {
        self.id = id
        self.ok = ok
        self.code = code
        self.error = error
        self.payload = payload
    }

    public static func success(id: UInt64, payload: [String: Any] = [:]) -> Reply {
        Reply(id: id, ok: true, payload: payload)
    }

    public static func failure(id: UInt64, code: String, message: String) -> Reply {
        Reply(id: id, ok: false, code: code, error: "\(code): \(message)")
    }

    /// Reserved keys always win over payload fields so a payload cannot corrupt the envelope.
    public func jsonObject() -> [String: Any] {
        var object = payload
        object.removeValue(forKey: "id")
        object.removeValue(forKey: "ok")
        object.removeValue(forKey: "code")
        object.removeValue(forKey: "error")
        object["id"] = id
        object["ok"] = ok
        if let code { object["code"] = code }
        if let error { object["error"] = error }
        return object
    }

    /// Serialize one JSON object without trailing newline. `LineWriter` adds `\n`.
    public func encodedLine() -> Data {
        let object = jsonObject()
        if JSONSerialization.isValidJSONObject(object),
           let data = try? JSONSerialization.data(withJSONObject: object, options: []) {
            return data
        }
        return Data(
            #"{"id":0,"ok":false,"code":"failed","error":"failed: reply encoding error"}"#.utf8
        )
    }
}
