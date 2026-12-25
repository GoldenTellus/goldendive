import Foundation

public struct AXCaptureRecord: Sendable {
    public let captureID: String
    public let table: String
    public let pid: pid_t
    public let app: String
    public let bundleID: String?
    public let elements: [AXElementInfo]
    public let truncated: Bool
    public let createdAt: Date

    public init(
        captureID: String, table: String, pid: pid_t, app: String, bundleID: String?,
        elements: [AXElementInfo], truncated: Bool, createdAt: Date = Date()
    ) {
        self.captureID = captureID
        self.table = table
        self.pid = pid
        self.app = app
        self.bundleID = bundleID
        self.elements = elements
        self.truncated = truncated
        self.createdAt = createdAt
    }
}

public struct AXCaptureMatch: Equatable, Sendable {
    public let captureID: String
    public let table: String
    public let pid: pid_t
    public let element: AXElementInfo
}

public enum AXCaptureError: Error, Equatable {
    case stale(String)
    case notFound(String)
}

public struct AXCaptureToken: Equatable, Sendable {
    public let captureID: String
    public let index: Int

    public static func parse(_ raw: String) -> AXCaptureToken? {
        let trimmed = raw.trimmingCharacters(in: .whitespaces)
        guard let colon = trimmed.firstIndex(of: ":") else { return nil }
        let capture = String(trimmed[..<colon])
        let indexText = String(trimmed[trimmed.index(after: colon)...])
        guard capture.hasPrefix("c"), capture.count > 1,
              capture.dropFirst().allSatisfy({ $0.isASCII && $0.isNumber }),
              !indexText.isEmpty,
              indexText.allSatisfy({ $0.isASCII && $0.isNumber }),
              let index = Int(indexText), index >= 1 else { return nil }
        return AXCaptureToken(captureID: capture, index: index)
    }

    public static func format(captureID: String, index: Int) -> String {
        "\(captureID):\(index)"
    }
}

/// Per-process snapshot table for `ax`. Element indices are snapshot-scoped:
/// callers pass `capture_id`, an `"<capture_id>:<n>"` token, or omit both to use
/// the app's latest snapshot. Stores only bounded metadata (never AXValue and
/// never secure fields), and keeps a small ring of captures so old ids fail
/// closed with `stale` once pruned.
public final class AXCaptureStore: @unchecked Sendable {
    private var records: [String: AXCaptureRecord] = [:]
    private var order: [String] = []
    private var latestByPID: [pid_t: String] = [:]
    private let maxRecords: Int

    public init(maxRecords: Int = 16) {
        self.maxRecords = max(4, maxRecords)
    }

    public func store(_ record: AXCaptureRecord) {
        records[record.captureID] = record
        order.removeAll { $0 == record.captureID }
        order.append(record.captureID)
        latestByPID[record.pid] = record.captureID
        while order.count > maxRecords {
            let evicted = order.removeFirst()
            records.removeValue(forKey: evicted)
        }
    }

    public func clear() {
        records.removeAll()
        order.removeAll()
        latestByPID.removeAll()
    }

    public func clear(pid: pid_t) {
        let ids = records.values.filter { $0.pid == pid }.map(\.captureID)
        for id in ids { records.removeValue(forKey: id) }
        order.removeAll { ids.contains($0) }
        if latestByPID[pid] != nil {
            latestByPID.removeValue(forKey: pid)
            if let remainingID = order.last(where: { records[$0]?.pid == pid }) {
                latestByPID[pid] = remainingID
            }
        }
    }

    public func record(for captureID: String) -> AXCaptureRecord? {
        records[captureID]
    }

    public func latest(pid: pid_t) -> AXCaptureRecord? {
        guard let id = latestByPID[pid] else { return nil }
        return records[id]
    }

    /// Resolves `capture_id` + `index` (or a token). `appPid` is the resolved
    /// app's pid when the request named one; a capture owned by another pid is
    /// rejected as stale (owner-index conflict).
    public func lookup(
        captureID: String?, token: String?, index: Int?, pid: pid_t?
    ) throws -> AXCaptureMatch {
        var resolvedCapture = captureID
        var resolvedIndex = index
        if let token {
            guard let parsed = AXCaptureToken.parse(token) else {
                throw AXCaptureError.notFound("invalid element token; expected c<capture>:<index>")
            }
            if resolvedCapture != nil, resolvedCapture != parsed.captureID {
                throw AXCaptureError.stale("capture_id and element token disagree")
            }
            resolvedCapture = parsed.captureID
            if resolvedIndex != nil, resolvedIndex != parsed.index {
                throw AXCaptureError.stale("index and element token disagree")
            }
            resolvedIndex = parsed.index
        }
        let record: AXCaptureRecord
        if let resolvedCapture {
            guard let found = records[resolvedCapture] else {
                throw AXCaptureError.stale("capture \(resolvedCapture) is stale; take a new ax snapshot")
            }
            if let pid, found.pid != pid {
                throw AXCaptureError.stale("capture \(resolvedCapture) belongs to another app")
            }
            record = found
        } else if let pid, let latest = latest(pid: pid) {
            record = latest
        } else if let pid {
            throw AXCaptureError.stale("no ax snapshot for pid \(pid); call ax first")
        } else {
            throw AXCaptureError.stale("element lookup requires app or capture_id")
        }
        guard let resolvedIndex, resolvedIndex >= 1 else {
            throw AXCaptureError.notFound("element index must be a positive integer")
        }
        guard let element = record.elements.first(where: { $0.n == resolvedIndex }) else {
            throw AXCaptureError.notFound("element index \(resolvedIndex) not in capture \(record.captureID)")
        }
        return AXCaptureMatch(
            captureID: record.captureID, table: record.table, pid: record.pid, element: element
        )
    }
}
