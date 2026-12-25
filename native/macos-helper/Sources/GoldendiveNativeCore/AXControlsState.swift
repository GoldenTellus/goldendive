import Foundation

/// Turn/candidate state for visible controls (scope SD-19 / C-02):
/// at most 3 candidates per turn, 350ms query budget, 45s candidate expiry,
/// selection invalidates the turn/capture (re-query required; no stale reuse).
public final class AXControlsState: @unchecked Sendable {
    public let budgetMs: Int
    public let ttl: TimeInterval
    public let maxCandidates: Int
    public let now: () -> Date
    private let lock = NSLock()
    private var latest: AXControlsTurn?
    private var consumedCaptures: Set<String> = []
    private var turnSequence: UInt64 = 0

    public init(
        budgetMs: Int = 350, ttl: TimeInterval = 45, maxCandidates: Int = 3,
        now: @escaping () -> Date = Date.init
    ) {
        self.budgetMs = max(1, budgetMs)
        self.ttl = ttl
        self.maxCandidates = max(1, min(maxCandidates, 3))
        self.now = now
    }

    public func elapsedMs(since start: Date) -> Int {
        Int(now().timeIntervalSince(start) * 1000)
    }

    public func checkBudget(since start: Date) throws {
        if elapsedMs(since: start) > budgetMs {
            throw HelperOpError.timeout(
                "controls query exceeded \(budgetMs)ms budget"
            )
        }
    }

    public func isCaptureConsumed(_ captureID: String) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return consumedCaptures.contains(captureID)
    }

    public func beginTurn(
        app: String, captureID: String, table: String,
        candidates: [AXControlCandidate], total: Int, truncated: Bool
    ) -> AXControlsTurn {
        lock.lock()
        defer { lock.unlock() }
        turnSequence &+= 1
        let created = now()
        let turn = AXControlsTurn(
            turnID: "ct\(turnSequence)", queryID: "axq_\(turnSequence)",
            captureID: captureID, table: table,
            controlsTable: "ui_\(captureID)", app: app, candidates: candidates,
            totalControls: total, truncated: truncated, createdAt: created,
            expiresAt: created.addingTimeInterval(ttl), selected: false
        )
        latest = turn
        return turn
    }

    public func select(
        turnID: String?, pickID: String?, ordinal: Int?
    ) throws -> AXControlSelectionResult {
        lock.lock()
        defer { lock.unlock() }
        guard let turn = latest else {
            throw HelperOpError.stale("no control candidates; query ax.controls first")
        }
        guard !turn.selected else {
            throw HelperOpError.stale(
                "control candidates were already used; re-query ax.controls"
            )
        }
        if let turnID, !turnID.isEmpty, turnID != turn.turnID, turnID != turn.queryID {
            throw HelperOpError.stale("control turn is stale; re-query ax.controls")
        }
        let current = now()
        guard current <= turn.expiresAt else {
            latest = nil
            throw HelperOpError.stale(
                "control candidates expired after \(Int(ttl))s; re-query ax.controls"
            )
        }
        var candidate: AXControlCandidate?
        if let pickID, !pickID.isEmpty {
            candidate = turn.candidates.first { $0.pickID == pickID }
            guard candidate != nil else {
                throw HelperOpError.stale("control candidate is stale; re-query ax.controls")
            }
            if let ordinal, ordinal != candidate?.ordinal {
                throw HelperOpError.invalidArgs("ordinal and choice disagree")
            }
        } else if let ordinal {
            guard ordinal >= 1, ordinal <= turn.candidates.count else {
                throw HelperOpError.invalidArgs(
                    "ordinal must be 1...\(turn.candidates.count)"
                )
            }
            candidate = turn.candidates[ordinal - 1]
        } else {
            throw HelperOpError.invalidArgs("selection requires choice or ordinal")
        }
        guard let chosen = candidate else {
            throw HelperOpError.notFound("control candidate not found")
        }
        latest = turn.markingSelected()
        consumedCaptures.insert(turn.captureID)
        return AXControlSelectionResult(turn: turn, candidate: chosen)
    }

    public func clear() {
        lock.lock()
        defer { lock.unlock() }
        latest = nil
        consumedCaptures.removeAll()
    }

    public func currentCandidateCount() -> Int {
        lock.lock()
        defer { lock.unlock() }
        guard let latest, now() <= latest.expiresAt else { return 0 }
        return latest.candidates.count
    }
}
