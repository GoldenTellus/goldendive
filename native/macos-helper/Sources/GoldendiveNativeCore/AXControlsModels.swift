import Foundation

public struct AXControlCandidate: Equatable, Sendable {
    public let pickID: String
    public let ordinal: Int
    public let n: Int
    public let role: String
    public let title: String?
    public let label: String?
    public let id: String?
    public let help: String?
    public let enabled: Bool?
    public let x: Int
    public let y: Int
    public let w: Int
    public let h: Int
    public let dangerous: AXDangerousIntent?

    public func jsonObject() -> [String: Any] {
        var out: [String: Any] = [
            "pick_id": pickID, "ordinal": ordinal, "n": n, "role": role,
            "x": x, "y": y, "w": w, "h": h
        ]
        if let title, !title.isEmpty { out["title"] = title }
        if let label, !label.isEmpty { out["label"] = label }
        if let id, !id.isEmpty { out["id"] = id }
        if let help, !help.isEmpty { out["help"] = help }
        if let enabled { out["enabled"] = enabled }
        if let dangerous { out["dangerous"] = dangerous.rawValue }
        return out
    }
}

public struct AXControlTableRow: Equatable, Sendable {
    public let n: Int
    public let title: String?
    public let label: String?
    public let cells: [AXControlTableCell]

    public func jsonObject() -> [String: Any] {
        var out: [String: Any] = ["n": n, "cells": cells.map { $0.jsonObject() }]
        if let title, !title.isEmpty { out["title"] = title }
        if let label, !label.isEmpty { out["label"] = label }
        return out
    }
}

public struct AXControlTableCell: Equatable, Sendable {
    public let n: Int
    public let role: String
    public let title: String?
    public let label: String?

    public func jsonObject() -> [String: Any] {
        var out: [String: Any] = ["n": n, "role": role]
        if let title, !title.isEmpty { out["title"] = title }
        if let label, !label.isEmpty { out["label"] = label }
        return out
    }
}

public struct AXControlsTableInfo: Equatable, Sendable {
    public let n: Int
    public let role: String
    public let title: String?
    public let label: String?
    public let rowCount: Int
    public let columnCount: Int
    public let headers: [String]
    public let rows: [AXControlTableRow]

    public func jsonObject() -> [String: Any] {
        var out: [String: Any] = [
            "n": n, "role": role, "row_count": rowCount,
            "column_count": columnCount, "headers": headers,
            "rows": rows.map { $0.jsonObject() }
        ]
        if let title, !title.isEmpty { out["title"] = title }
        if let label, !label.isEmpty { out["label"] = label }
        return out
    }
}

public struct AXControlsTurn: Equatable, Sendable {
    public let turnID: String
    public let queryID: String
    public let captureID: String
    public let table: String
    public let controlsTable: String
    public let app: String
    public let candidates: [AXControlCandidate]
    public let totalControls: Int
    public let truncated: Bool
    public let createdAt: Date
    public let expiresAt: Date
    public let selected: Bool

    public init(
        turnID: String, queryID: String, captureID: String, table: String,
        controlsTable: String, app: String, candidates: [AXControlCandidate],
        totalControls: Int, truncated: Bool, createdAt: Date, expiresAt: Date,
        selected: Bool = false
    ) {
        self.turnID = turnID
        self.queryID = queryID
        self.captureID = captureID
        self.table = table
        self.controlsTable = controlsTable
        self.app = app
        self.candidates = candidates
        self.totalControls = totalControls
        self.truncated = truncated
        self.createdAt = createdAt
        self.expiresAt = expiresAt
        self.selected = selected
    }

    public func markingSelected() -> AXControlsTurn {
        AXControlsTurn(
            turnID: turnID, queryID: queryID, captureID: captureID, table: table,
            controlsTable: controlsTable, app: app, candidates: candidates,
            totalControls: totalControls, truncated: truncated,
            createdAt: createdAt, expiresAt: expiresAt, selected: true
        )
    }
}

public struct AXControlSelectionResult: Equatable, Sendable {
    public let turn: AXControlsTurn
    public let candidate: AXControlCandidate
}
