import Foundation

/// A validated helper request. `fields` holds all request fields except `id`/`op`/`auth`.
public struct ParsedRequest {
    public let id: UInt64
    public let op: String
    public let auth: String?
    public let fields: [String: Any]

    public init(id: UInt64, op: String, auth: String?, fields: [String: Any]) {
        self.id = id
        self.op = op
        self.auth = auth
        self.fields = fields
    }
}

public enum ParseOutcome {
    case request(ParsedRequest)
    case invalid(Reply)
    case blank
}

/// Parses one request line. Malformed, non-UTF-8, or id-invalid lines reply with id 0.
public enum RequestParser {
    public static func parse(_ line: Data) -> ParseOutcome {
        guard let text = String(data: line, encoding: .utf8) else {
            return .invalid(
                Reply.failure(
                    id: 0,
                    code: HelperErrorCode.invalidArgs,
                    message: "request line is not valid UTF-8"
                )
            )
        }
        if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return .blank
        }

        let object: Any
        do {
            object = try JSONSerialization.jsonObject(with: line, options: [])
        } catch {
            return .invalid(
                Reply.failure(id: 0, code: HelperErrorCode.invalidArgs, message: "malformed JSON")
            )
        }
        guard let fields = object as? [String: Any] else {
            return .invalid(
                Reply.failure(
                    id: 0,
                    code: HelperErrorCode.invalidArgs,
                    message: "request must be a JSON object"
                )
            )
        }
        guard let id = parseID(fields["id"]) else {
            return .invalid(
                Reply.failure(
                    id: 0,
                    code: HelperErrorCode.invalidArgs,
                    message: "missing or invalid id"
                )
            )
        }
        guard let op = fields["op"] as? String, !op.isEmpty else {
            return .invalid(
                Reply.failure(
                    id: id,
                    code: HelperErrorCode.invalidArgs,
                    message: "missing or invalid op"
                )
            )
        }

        var args = fields
        args.removeValue(forKey: "id")
        args.removeValue(forKey: "op")
        args.removeValue(forKey: "auth")
        return .request(
            ParsedRequest(id: id, op: op, auth: fields["auth"] as? String, fields: args)
        )
    }

    /// Accept JSON integers in the non-negative u64 range. Reject booleans, strings,
    /// nulls, negatives, and fractional/floating numbers (matching serde `as_u64`).
    static func parseID(_ raw: Any?) -> UInt64? {
        guard let raw else { return nil }
        if CFGetTypeID(raw as CFTypeRef) == CFBooleanGetTypeID() { return nil }
        guard let number = raw as? NSNumber else { return nil }
        let objCType = String(cString: number.objCType)
        switch objCType {
        case "Q":
            return number.uint64Value
        case "i", "s", "l", "q", "I", "S", "L":
            let signed = number.int64Value
            guard signed >= 0 else { return nil }
            return UInt64(signed)
        default:
            return nil
        }
    }
}
