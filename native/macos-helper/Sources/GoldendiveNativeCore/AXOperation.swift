import Foundation

/// Read-only `ax` operation. Never prompts, injects input, reads AXValue or
/// exposes values of secure fields. Auth is enforced by `HelperSession` first.
public struct AXQueryService {
    let resolver: AXAppResolving
    let reader: AXTreeReading
    public let captures: AXCaptureStore
    var captureSequence: UInt64 = 0
    let directoryBackend: AXDirectoryBackend
    let localPathProbe: AXLocalPathProbing
    public let authCards: AXAuthCardRegistry
    var directoryState: AXDirectoryState
    var controlsState: AXControlsState

    public init(
        resolver: AXAppResolving = SystemAXAppResolver(),
        reader: AXTreeReading = SystemAXTreeReader(),
        captures: AXCaptureStore = AXCaptureStore(),
        directoryBackend: AXDirectoryBackend = SystemAXDirectoryBackend(),
        localPathProbe: AXLocalPathProbing = SystemAXLocalPathProbe(),
        authCards: AXAuthCardRegistry = AXAuthCardRegistry(),
        directoryState: AXDirectoryState = AXDirectoryState(),
        controlsState: AXControlsState = AXControlsState()
    ) {
        self.resolver = resolver
        self.reader = reader
        self.captures = captures
        self.directoryBackend = directoryBackend
        self.localPathProbe = localPathProbe
        self.authCards = authCards
        self.directoryState = directoryState
        self.controlsState = controlsState
    }

    public mutating func reset() {
        captures.clear()
        directoryState.clear()
        controlsState.clear()
        authCards.clearPending()
    }

    public mutating func handle(
        id: UInt64,
        fields: [String: Any],
        accessibility: Bool,
        limits: AXTreeLimits = AXTreeLimits()
    ) -> Reply {
        guard let rawApp = fields["app"] as? String,
              !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return Reply.failure(
                id: id,
                code: HelperErrorCode.invalidArgs,
                message: "ax requires a non-empty string 'app'"
            )
        }
        let query = rawApp.trimmingCharacters(in: .whitespacesAndNewlines)
        // Fail closed without prompting when Accessibility is not granted.
        guard accessibility else {
            return permissionFailure(id: id)
        }

        let resolved: AXResolvedApp
        switch resolver.resolve(query: query) {
        case .found(let app):
            resolved = app
        case .notFound:
            return Reply.failure(
                id: id,
                code: HelperErrorCode.notFound,
                message: "application not found or not running: \(sanitize(query, limit: 80))"
            )
        case .ambiguous(let count):
            return Reply.failure(
                id: id,
                code: HelperErrorCode.ambiguous,
                message: "multiple running applications match '\(sanitize(query, limit: 80))' (\(count))"
            )
        }

        let read: AXReadResult
        do {
            read = try reader.read(pid: resolved.pid, limits: limits)
        } catch AXReadError.permission {
            return permissionFailure(id: id)
        } catch AXReadError.failed(let message) {
            return Reply.failure(
                id: id,
                code: HelperErrorCode.failed,
                message: "accessibility read failed: \(sanitize(message, limit: 120))"
            )
        } catch {
            return Reply.failure(
                id: id,
                code: HelperErrorCode.failed,
                message: "accessibility read failed"
            )
        }

        let appName = AXText.clean(resolved.name, limit: limits.maxTextLength)
        let snapshot = AXTreeBuilder.build(
            root: read.root,
            appName: appName,
            windowTitle: read.windowTitle,
            windowFrame: read.windowFrame,
            limits: limits
        )
        let truncated = snapshot.truncated || read.truncated
        captureSequence &+= 1
        let captureID = "c\(captureSequence)"
        let table = "t\(captureSequence)"
        var payload: [String: Any] = [
            "text": snapshot.text,
            "capture_id": captureID,
            "table": table,
            "app": appName.isEmpty ? "unknown" : appName,
            "pid": Int(resolved.pid),
            "elements": snapshot.elements.map { $0.jsonObject() },
            "element_count": snapshot.elements.count,
            "truncated": truncated
        ]
        if let bundleID = resolved.bundleID {
            let cleaned = AXText.clean(bundleID, limit: 120)
            if !cleaned.isEmpty { payload["bundle_id"] = cleaned }
        }
        if let frame = snapshot.frame {
            payload["frame"] = [frame.width, frame.height]
        }
        captures.store(
            AXCaptureRecord(
                captureID: captureID,
                table: table,
                pid: resolved.pid,
                app: appName,
                bundleID: resolved.bundleID,
                elements: snapshot.elements,
                truncated: truncated
            )
        )
        return Reply.success(id: id, payload: payload)
    }

    private func permissionFailure(id: UInt64) -> Reply {
        Reply.failure(
            id: id,
            code: HelperErrorCode.permission,
            message: "accessibility permission is not granted"
        )
    }

    private func sanitize(_ value: String, limit: Int) -> String {
        var out = ""
        for character in value {
            if out.count >= limit { return out + "..." }
            if character.isNewline || character == "\t" {
                out.append(" ")
            } else if let scalar = character.unicodeScalars.first,
                      scalar.value < 0x20 || scalar.value == 0x7F {
                out.append("?")
            } else {
                out.append(character)
            }
        }
        return out
    }
}
