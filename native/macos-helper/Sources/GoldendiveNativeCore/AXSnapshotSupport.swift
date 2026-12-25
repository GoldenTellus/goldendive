import Foundation

public struct AXSnapshotOutcome: Sendable {
    public let record: AXCaptureRecord
    public let snapshot: AXSnapshot
    public let resolved: AXResolvedApp
    public let truncated: Bool
}

extension AXQueryService {
    /// Builds one bounded read-only snapshot, stores it in the shared capture
    /// table and returns the monotonic capture id/table. Same reader, bounds,
    /// secure gate and owner metadata as `ax`; never reads AXValue.
    mutating func makeSnapshot(
        app rawApp: String,
        accessibility: Bool,
        limits: AXTreeLimits = AXTreeLimits()
    ) throws -> AXSnapshotOutcome {
        guard accessibility else {
            throw HelperOpError.permission("accessibility permission is not granted")
        }
        let query = rawApp.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else {
            throw HelperOpError.invalidArgs("app must be a non-empty string")
        }
        let resolved: AXResolvedApp
        switch resolver.resolve(query: query) {
        case .found(let app):
            resolved = app
        case .notFound:
            throw HelperOpError.notFound(
                "application not found or not running: \(HelperText.sanitize(query, limit: 80))"
            )
        case .ambiguous(let count):
            throw HelperOpError.ambiguous(query, count)
        }
        let read: AXReadResult
        do {
            read = try reader.read(pid: resolved.pid, limits: limits)
        } catch AXReadError.permission {
            throw HelperOpError.permission("accessibility permission is not granted")
        } catch AXReadError.failed(let message) {
            throw HelperOpError.failed(
                "accessibility read failed: \(HelperText.sanitize(message, limit: 120))"
            )
        } catch {
            throw HelperOpError.failed("accessibility read failed")
        }
        let appName = AXText.clean(resolved.name, limit: limits.maxTextLength)
        let snapshot = AXTreeBuilder.build(
            root: read.root, appName: appName, windowTitle: read.windowTitle,
            windowFrame: read.windowFrame, limits: limits
        )
        let truncated = snapshot.truncated || read.truncated
        captureSequence &+= 1
        let captureID = "c\(captureSequence)"
        let table = "t\(captureSequence)"
        let record = AXCaptureRecord(
            captureID: captureID, table: table, pid: resolved.pid, app: appName,
            bundleID: resolved.bundleID, elements: snapshot.elements, truncated: truncated
        )
        captures.store(record)
        return AXSnapshotOutcome(
            record: record, snapshot: snapshot, resolved: resolved, truncated: truncated
        )
    }

    public mutating func snapshot(
        app: String, accessibility: Bool, limits: AXTreeLimits = AXTreeLimits()
    ) throws -> AXSnapshotOutcome {
        try makeSnapshot(app: app, accessibility: accessibility, limits: limits)
    }
}
