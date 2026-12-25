import Foundation

extension AXQueryService {
    /// Selection of a control candidate never authorizes consume/delete by
    /// ordinal or pick id alone. Dangerous candidates require a single-use
    /// authorization card (microphone evidence + sentence-ending + final
    /// transcript) registered by the trusted host; selection invalidates the
    /// turn/capture so the caller must re-query before the next action.
    mutating func handleControlsSelection(
        id: UInt64, fields: [String: Any]
    ) throws -> Reply {
        let turnID = try parseFirstString(fields, keys: ["turn_id", "query_id"])
        let pickID = try parseOptionalString(fields, keys: ["choice", "pick_id", "pick"])
        var ordinal: Int?
        var ordinalKeys: [Int] = []
        for key in ["ordinal", "candidate"] {
            guard let raw = fields[key], !(raw is NSNull) else { continue }
            guard let value = JSONSupport.int(raw), value >= 1 else {
                throw HelperOpError.invalidArgs("\(key) must be a positive integer")
            }
            ordinalKeys.append(value)
        }
        if let first = ordinalKeys.first {
            guard ordinalKeys.allSatisfy({ $0 == first }) else {
                throw HelperOpError.invalidArgs("ordinal and candidate disagree")
            }
            ordinal = first
        }
        guard pickID != nil || ordinal != nil else {
            throw HelperOpError.invalidArgs("selection requires choice or ordinal")
        }
        let result = try controlsState.select(
            turnID: turnID, pickID: pickID, ordinal: ordinal
        )
        let turn = result.turn
        let candidate = result.candidate
        var authorized = false
        if let dangerous = candidate.dangerous {
            let cardID = try parseOptionalString(fields, keys: ["auth_card_id"])
            _ = try authCards.consume(
                cardID: cardID, intent: dangerous, target: candidate.pickID,
                now: controlsState.now()
            )
            authorized = true
        }
        var payload: [String: Any] = [
            "selected": true,
            "op": "ax.controls",
            "pick_id": candidate.pickID,
            "ordinal": candidate.ordinal,
            "n": candidate.n,
            "role": candidate.role,
            "x": candidate.x, "y": candidate.y, "w": candidate.w, "h": candidate.h,
            "capture_id": turn.captureID,
            "table": turn.table,
            "controls_table": turn.controlsTable,
            "query_id": turn.queryID,
            "turn_id": turn.turnID,
            "requery_required": true,
            "selection_is_authorization": false
        ]
        if let title = candidate.title, !title.isEmpty { payload["title"] = title }
        if let label = candidate.label, !label.isEmpty { payload["label"] = label }
        if let dangerous = candidate.dangerous {
            payload["dangerous"] = dangerous.rawValue
            payload["authorization_card_used"] = authorized
        }
        return Reply.success(id: id, payload: payload)
    }

    private func parseOptionalString(
        _ fields: [String: Any], keys: [String]
    ) throws -> String? {
        var found: String?
        for key in keys {
            guard let raw = fields[key], !(raw is NSNull) else { continue }
            guard let value = raw as? String, !value.isEmpty else {
                throw HelperOpError.invalidArgs("\(key) must be a non-empty string")
            }
            if let existing = found, existing != value {
                throw HelperOpError.invalidArgs("\(keys.joined(separator: "/")) disagree")
            }
            found = value
        }
        return found
    }

    private func parseFirstString(
        _ fields: [String: Any], keys: [String]
    ) throws -> String? {
        for key in keys {
            guard let raw = fields[key], !(raw is NSNull) else { continue }
            guard let value = raw as? String, !value.isEmpty else {
                throw HelperOpError.invalidArgs("\(key) must be a non-empty string")
            }
            return value
        }
        return nil
    }
}
