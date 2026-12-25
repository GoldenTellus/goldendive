import Foundation

struct AXControlsSnapshot {
    let app: String
    let pid: pid_t
    let captureID: String
    let table: String
    let elements: [AXElementInfo]
    let truncated: Bool
    let bundleID: String?
}

extension AXQueryService {
    /// `ax.query` / `ax.controls`: visible controls from a fresh snapshot (or
    /// a still-valid capture), at most 3 candidates, 350ms budget, 45s expiry.
    public mutating func handleControls(
        id: UInt64, op: String, fields: [String: Any], accessibility: Bool
    ) -> Reply {
        do {
            guard accessibility else {
                throw HelperOpError.permission("accessibility permission is not granted")
            }
            if AXControlsOps.hasSelectionFields(fields) {
                return try handleControlsSelection(id: id, fields: fields)
            }
            let started = controlsState.now()
            let snapshot = try loadControlsSnapshot(
                fields: fields, accessibility: accessibility
            )
            try controlsState.checkBudget(since: started)
            let built = try AXControlsBuilder.candidates(
                elements: snapshot.elements,
                captureID: snapshot.captureID,
                maxCandidates: controlsState.maxCandidates,
                budgetCheck: { try controlsState.checkBudget(since: started) }
            )
            try controlsState.checkBudget(since: started)
            let turn = controlsState.beginTurn(
                app: snapshot.app, captureID: snapshot.captureID,
                table: snapshot.table, candidates: built.candidates,
                total: built.total, truncated: built.truncated || snapshot.truncated
            )
            let candidateJSON = turn.candidates.map { $0.jsonObject() }
            var payload: [String: Any] = [
                "op": op,
                "query_id": turn.queryID,
                "turn_id": turn.turnID,
                "capture_id": turn.captureID,
                "table": turn.table,
                "controls_table": turn.controlsTable,
                "app": AXText.clean(turn.app, limit: 120),
                "pid": Int(snapshot.pid),
                "candidates": candidateJSON,
                "elements": candidateJSON,
                "count": turn.candidates.count,
                "total_controls": turn.totalControls,
                "truncated": turn.truncated,
                "budget_ms": controlsState.budgetMs,
                "candidate_ttl_ms": Int(controlsState.ttl * 1000)
            ]
            if let bundleID = snapshot.bundleID {
                payload["bundle_id"] = AXText.clean(bundleID, limit: 120)
            }
            return Reply.success(id: id, payload: payload)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    /// `ax.controls.table`: bounded table rows/columns metadata from the same
    /// snapshot path; secure fields/subtrees are never listed and AXValue is
    /// never read.
    public mutating func handleControlsTable(
        id: UInt64, fields: [String: Any], accessibility: Bool
    ) -> Reply {
        do {
            guard accessibility else {
                throw HelperOpError.permission("accessibility permission is not granted")
            }
            let started = controlsState.now()
            let snapshot = try loadControlsSnapshot(
                fields: fields, accessibility: accessibility
            )
            try controlsState.checkBudget(since: started)
            let tables = try AXControlsBuilder.tables(
                from: snapshot.elements,
                captureID: snapshot.captureID,
                budgetCheck: { try controlsState.checkBudget(since: started) }
            )
            try controlsState.checkBudget(since: started)
            return Reply.success(id: id, payload: [
                "op": "ax.controls.table",
                "query_id": "ui_\(snapshot.captureID)",
                "capture_id": snapshot.captureID,
                "table": snapshot.table,
                "controls_table": "ui_\(snapshot.captureID)",
                "app": AXText.clean(snapshot.app, limit: 120),
                "pid": Int(snapshot.pid),
                "tables": tables.map { $0.jsonObject() },
                "table_count": tables.count,
                "budget_ms": controlsState.budgetMs,
                "truncated": snapshot.truncated
            ])
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    mutating func loadControlsSnapshot(
        fields: [String: Any], accessibility: Bool
    ) throws -> AXControlsSnapshot {
        if let rawCapture = fields["capture_id"], !(rawCapture is NSNull) {
            guard let captureID = rawCapture as? String, !captureID.isEmpty else {
                throw HelperOpError.invalidArgs("capture_id must be a non-empty string")
            }
            guard let record = captures.record(for: captureID) else {
                throw HelperOpError.stale(
                    "capture \(captureID) is stale; take a new ax snapshot"
                )
            }
            if let rawApp = fields["app"], !(rawApp is NSNull) {
                guard let app = rawApp as? String,
                      !app.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                    throw HelperOpError.invalidArgs("app must be a non-empty string")
                }
                let resolved = try resolveControlsApp(query: app)
                guard resolved.pid == record.pid else {
                    throw HelperOpError.stale(
                        "capture \(captureID) belongs to another app"
                    )
                }
            }
            guard !controlsState.isCaptureConsumed(captureID) else {
                throw HelperOpError.stale(
                    "capture \(captureID) was used for a selection; re-query ax.controls"
                )
            }
            return AXControlsSnapshot(
                app: record.app, pid: record.pid, captureID: record.captureID,
                table: record.table, elements: record.elements,
                truncated: record.truncated, bundleID: record.bundleID
            )
        }
        guard let rawApp = fields["app"], !(rawApp is NSNull) else {
            throw HelperOpError.invalidArgs("controls requires a non-empty string 'app'")
        }
        guard let app = rawApp as? String,
              !app.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw HelperOpError.invalidArgs("controls requires a non-empty string 'app'")
        }
        let outcome = try makeSnapshot(app: app, accessibility: accessibility)
        return AXControlsSnapshot(
            app: outcome.resolved.name, pid: outcome.resolved.pid,
            captureID: outcome.record.captureID, table: outcome.record.table,
            elements: outcome.snapshot.elements, truncated: outcome.truncated,
            bundleID: outcome.resolved.bundleID
        )
    }

    private func resolveControlsApp(query raw: String) throws -> AXResolvedApp {
        let query = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        switch resolver.resolve(query: query) {
        case .found(let app):
            return app
        case .notFound:
            throw HelperOpError.notFound(
                "application not found or not running: \(HelperText.sanitize(query, limit: 80))"
            )
        case .ambiguous(let count):
            throw HelperOpError.ambiguous(query, count)
        }
    }
}

public enum AXControlsOps {
    public static func hasSelectionFields(_ fields: [String: Any]) -> Bool {
        for key in ["choice", "pick_id", "pick", "ordinal", "candidate"] {
            if let value = fields[key], !(value is NSNull) { return true }
        }
        return false
    }
}
