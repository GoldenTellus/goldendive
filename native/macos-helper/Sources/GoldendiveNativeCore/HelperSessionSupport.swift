import Foundation

extension HelperSession {
    mutating func handleReset(id: UInt64, fields: [String: Any]) -> SessionOutcome {
        if let app = fields["app"], !(app is String), !(app is NSNull) {
            return .reply(Reply.failure(
                id: id, code: HelperErrorCode.invalidArgs, message: "app must be a string"
            ))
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
    }

    func statusPayload() -> [String: Any] {
        let status = permissions.current()
        return [
            "pid": pid, "version": version,
            "accessibility": status.accessibility,
            "screenRecording": status.screenRecording,
            "auth_required": auth.isRequired, "session": session.current().reason
        ]
    }

    func sanitizeOp(_ op: String) -> String {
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
