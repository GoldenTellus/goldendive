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

/// Protocol dispatcher for the macOS native helper.
///
/// Every op validates arguments, checks permissions fail-closed, and returns a
/// structured error instead of pretending success. Secure fields are never read
/// (besides role/subrole/identifier for the security gate) or typed into.
public struct HelperSession {
    public let pid: Int
    public let version: String
    public let auth: HelperAuth
    private let permissions: PermissionProbing
    private var axService: AXQueryService
    private var state: HelperState
    private let session: SessionProbing
    private let appOps: AppOps
    private let openOps: OpenOps
    private let axOps: AXLiveOps
    private var input: InputService
    private let capture: CaptureService
    private let audio: AudioService

    public init(
        pid: Int = Int(getpid()),
        version: String = helperVersion,
        auth: HelperAuth,
        permissions: PermissionProbing = SystemPermissionProbe(),
        axService: AXQueryService = AXQueryService(),
        state: HelperState = HelperState(),
        apps: RunningApps = SystemRunningApps(),
        appOps: AppOps? = nil,
        axLive: AXLiveBackend = SystemAXLiveBackend(),
        input: InputService? = nil,
        capture: CaptureService? = nil,
        audio: AudioService? = nil,
        session: SessionProbing = SystemSessionProbe(),
        openBackend: OpenBackend = SystemOpenBackend(),
        appLocator: AppLocator = SystemAppLocator()
    ) {
        let ax = axService
        self.pid = pid
        self.version = version
        self.auth = auth
        self.permissions = permissions
        self.axService = ax
        self.state = state
        self.session = session
        self.appOps = appOps ?? AppOps(apps: apps)
        self.openOps = OpenOps(apps: apps, backend: openBackend, locator: appLocator)
        self.axOps = AXLiveOps(apps: apps, captures: ax.captures, live: axLive)
        self.input = input ?? InputService(
            apps: apps, captures: ax.captures, live: axLive,
            session: session
        )
        self.capture = capture ?? CaptureService(apps: apps)
        self.audio = audio ?? AudioService(session: session)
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

        let status = permissions.current()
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
            return .reply(
                axService.handle(id: id, fields: request.fields, accessibility: status.accessibility)
            )
        case "query":
            state.noteRequest()
            return .reply(
                axService.handleQuery(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "element":
            state.noteRequest()
            return .reply(
                axOps.handleElement(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "act":
            state.noteRequest()
            return .reply(
                axOps.handleAct(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "pid":
            state.noteRequest()
            return .reply(appOps.handlePid(id: id, fields: request.fields))
        case "windows":
            state.noteRequest()
            return .reply(appOps.handleWindows(id: id, fields: request.fields))
        case "window":
            state.noteRequest()
            return .reply(appOps.handleWindow(id: id, fields: request.fields))
        case "quit":
            state.noteRequest()
            return .reply(appOps.handleQuit(id: id, fields: request.fields))
        case "open":
            state.noteRequest()
            return .reply(openOps.handleOpen(id: id, fields: request.fields))
        case "click":
            state.noteRequest()
            return .reply(
                input.handleClick(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "drag":
            state.noteRequest()
            return .reply(
                input.handleDrag(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "scroll":
            state.noteRequest()
            return .reply(
                input.handleScroll(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "type":
            state.noteRequest()
            return .reply(
                input.handleType(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "typetarget":
            state.noteRequest()
            return .reply(
                input.handleTypeTarget(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "key":
            state.noteRequest()
            return .reply(
                input.handleKey(
                    id: id, fields: request.fields, accessibility: status.accessibility
                )
            )
        case "frame":
            state.noteRequest()
            return .reply(
                capture.handleFrame(
                    id: id, fields: request.fields,
                    screenRecording: status.screenRecording
                )
            )
        case "hash":
            state.noteRequest()
            return .reply(
                capture.handleHash(
                    id: id, fields: request.fields,
                    screenRecording: status.screenRecording
                )
            )
        case "screenshot", "fullscreen", "region", "display_frame":
            state.noteRequest()
            return .reply(
                capture.handleCapture(
                    id: id, op: request.op, fields: request.fields,
                    screenRecording: status.screenRecording
                )
            )
        case "displays":
            state.noteRequest()
            return .reply(capture.handleDisplays(id: id, fields: request.fields))
        case "mirror_status":
            state.noteRequest()
            return .reply(capture.handleMirrorStatus(id: id, fields: request.fields))
        case "audio.status", "audio.capture.start", "audio.capture.stop",
             "audio.capture.cancel", "audio.capture.read", "audio.play",
             "audio.stop", "audio.mute", "audio.barge_in",
             "audio.permission.request", "tts.speak", "tts.stop", "tts.voices":
            state.noteRequest()
            return .reply(audio.handle(id: id, op: request.op, fields: request.fields))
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
            axService.reset()
            input.reset()
            audio.reset()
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
            audio.shutdown()
            return .shutdown(
                Reply.success(id: id, payload: ["shutdown": true, "pid": pid])
            )
        default:
            state.noteRequest()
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
            "auth_required": auth.isRequired,
            "session": session.current().reason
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
