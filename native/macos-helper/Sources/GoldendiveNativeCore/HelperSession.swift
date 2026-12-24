import Foundation

public enum SessionOutcome {
    case reply(Reply)
    case shutdown(Reply)

    public var enclosedReply: Reply {
        switch self {
        case .reply(let reply), .shutdown(let reply):
            return reply
        }
    }
}

/// Protocol dispatcher for the macOS native helper scaffold.
///
/// Truthfulness rule: operations that would need OS authority (screen capture,
/// input injection, hashing, AX actions) return `unimplemented` and never touch
/// OS input or pretend success. Implemented: `ping`/`health` (read-only TCC
/// preflight), read-only `ax`, `reset`, and `shutdown`/`bye`.
public struct HelperSession {
    public let pid: Int
    public let version: String
    public let auth: HelperAuth
    private let permissions: PermissionProbing
    private var axService: AXQueryService
    private var state: HelperState

    private static let knownUnimplementedOps: Set<String> = [
        "frame", "act", "query", "hash",
        "pid", "quit", "windows", "window", "element", "click", "drag", "scroll",
        "type", "typetarget", "key", "screenshot", "fullscreen", "region", "displays",
        "display_frame", "mirror_status"
    ]

    public init(
        pid: Int = Int(getpid()),
        version: String = helperVersion,
        auth: HelperAuth,
        permissions: PermissionProbing = SystemPermissionProbe(),
        axService: AXQueryService = AXQueryService(),
        state: HelperState = HelperState()
    ) {
        self.pid = pid
        self.version = version
        self.auth = auth
        self.permissions = permissions
        self.axService = axService
        self.state = state
    }

    /// Parse and dispatch one request line. Returns nil for blank lines.
    public mutating func handleLine(_ data: Data) -> SessionOutcome? {
        switch RequestParser.parse(data) {
        case .blank:
            return nil
        case .invalid(let reply):
            return .reply(reply)
        case .request(let request):
            return handle(request)
        }
    }

    /// Oversized lines cannot be parsed; reply with id 0 and recover for the next line.
    public mutating func handleOversizedLine() -> SessionOutcome {
        .reply(
            Reply.failure(
                id: 0,
                code: HelperErrorCode.invalidArgs,
                message: "request line exceeds \(helperMaxLineBytes) bytes"
            )
        )
    }

    /// Dispatch a parsed request. Authentication is checked before every op,
    /// including ping/health/reset/shutdown.
    public mutating func handle(_ request: ParsedRequest) -> SessionOutcome {
        let id = request.id
        guard auth.verify(request.auth) else {
            state.noteRequest()
            state.noteAuthFailure()
            return .reply(
                Reply.failure(
                    id: id,
                    code: HelperErrorCode.authFailed,
                    message: "missing or invalid auth token"
                )
            )
        }

        switch request.op {
        case "ping":
            state.noteRequest()
            var payload = statusPayload()
            payload["pong"] = true
            return .reply(Reply.success(id: id, payload: payload))
        case "health":
            state.noteRequest()
            return .reply(Reply.success(id: id, payload: statusPayload()))
        case "ax":
            state.noteRequest()
            let accessibility = permissions.current().accessibility
            return .reply(
                axService.handle(id: id, fields: request.fields, accessibility: accessibility)
            )
        case "reset":
            if let app = request.fields["app"], !(app is String), !(app is NSNull) {
                state.noteRequest()
                return .reply(
                    Reply.failure(
                        id: id,
                        code: HelperErrorCode.invalidArgs,
                        message: "app must be a string"
                    )
                )
            }
            let summary = state.reset()
            return .reply(
                Reply.success(
                    id: id,
                    payload: [
                        "reset": true,
                        "reset_count": summary.resetCount,
                        "cleared_requests": summary.clearedRequests,
                        "cleared_auth_failures": summary.clearedAuthFailures
                    ]
                )
            )
        case "shutdown", "bye":
            state.noteRequest()
            return .shutdown(
                Reply.success(id: id, payload: ["shutdown": true, "pid": pid])
            )
        default:
            state.noteRequest()
            if HelperSession.knownUnimplementedOps.contains(request.op) {
                return .reply(
                    Reply.failure(
                        id: id,
                        code: HelperErrorCode.unimplemented,
                        message: "op '\(request.op)' is not implemented in the native helper skeleton"
                    )
                )
            }
            return .reply(
                Reply.failure(
                    id: id,
                    code: HelperErrorCode.unsupported,
                    message: "unknown op '\(sanitizeOp(request.op))'"
                )
            )
        }
    }

    private func statusPayload() -> [String: Any] {
        let status = permissions.current()
        return [
            "pid": pid,
            "version": version,
            "accessibility": status.accessibility,
            "screenRecording": status.screenRecording,
            "auth_required": auth.isRequired
        ]
    }

    private func sanitizeOp(_ op: String) -> String {
        let limit = 64
        let bytes = op.utf8.prefix(limit).map { byte -> Character in
            if byte >= 0x20, byte <= 0x7E { return Character(UnicodeScalar(byte)) }
            return "?"
        }
        var rendered = String(bytes)
        if rendered.isEmpty { rendered = "<invalid>" }
        return op.utf8.count > limit ? rendered + "..." : rendered
    }
}
