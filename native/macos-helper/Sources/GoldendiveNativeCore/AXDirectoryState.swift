import Foundation

/// Bounded token store for `ax.directory*` captures and rows. Tokens are bound
/// to the current directory fingerprint/capture and expire after `ttl` seconds;
/// directory/row changes are revalidated fail-closed in `AXDirectoryOps`.
public final class AXDirectoryState: @unchecked Sendable {
    private let lock = NSLock()
    private var bindings: [String: AXDirectoryBinding] = [:]
    private var order: [String] = []
    private var captureSequence: UInt64 = 0
    private let maxTokens: Int
    private let ttl: TimeInterval
    private let now: () -> Date

    public init(
        maxTokens: Int = 256, ttl: TimeInterval = 45,
        now: @escaping () -> Date = Date.init
    ) {
        self.maxTokens = max(4, maxTokens)
        self.ttl = ttl
        self.now = now
    }

    public func nextCapture() -> (captureID: String, table: String) {
        lock.lock()
        defer { lock.unlock() }
        captureSequence &+= 1
        return ("d\(captureSequence)", "td\(captureSequence)")
    }

    public func tokenTTLMs() -> Int { Int(ttl * 1000) }

    public func makeToken(scope: AXDirectoryScope) -> String {
        let uuid = UUID().uuidString.lowercased()
        return scope == .local ? "dir_local-\(uuid)" : "dir_\(uuid)"
    }

    @discardableResult
    public func store(
        token: String,
        captureID: String,
        table: String,
        scope: AXDirectoryScope,
        app: String,
        pid: pid_t,
        windowID: UInt32?,
        windowTitle: String,
        directoryPath: String?,
        fingerprint: String,
        row: AXDirectoryRowBinding?,
        rows: [AXDirectoryRowBinding]
    ) -> AXDirectoryBinding {
        lock.lock()
        defer { lock.unlock() }
        let created = now()
        let binding = AXDirectoryBinding(
            token: token, captureID: captureID, table: table, scope: scope,
            app: app, pid: pid, windowID: windowID, windowTitle: windowTitle,
            directoryPath: directoryPath, fingerprint: fingerprint, row: row,
            rows: rows, createdAt: created,
            expiresAt: created.addingTimeInterval(ttl)
        )
        pruneLocked(now: created)
        bindings[token] = binding
        order.removeAll { $0 == token }
        order.append(token)
        while order.count > maxTokens {
            let evicted = order.removeFirst()
            bindings.removeValue(forKey: evicted)
        }
        return binding
    }

    public func lookup(_ token: String) throws -> AXDirectoryBinding {
        lock.lock()
        defer { lock.unlock() }
        let current = now()
        pruneLocked(now: current)
        guard let binding = bindings[token] else {
            throw HelperOpError.stale(
                "directory token is unknown or expired; re-query ax.directory"
            )
        }
        guard current <= binding.expiresAt else {
            bindings.removeValue(forKey: token)
            order.removeAll { $0 == token }
            throw HelperOpError.stale("directory token expired; re-query ax.directory")
        }
        return binding
    }

    public func consumeCapture(_ captureID: String) {
        lock.lock()
        defer { lock.unlock() }
        let tokens = bindings.values
            .filter { $0.captureID == captureID }
            .map(\.token)
        for token in tokens {
            bindings.removeValue(forKey: token)
        }
        order.removeAll { tokens.contains($0) }
    }

    public func clear() {
        lock.lock()
        defer { lock.unlock() }
        bindings.removeAll()
        order.removeAll()
    }

    public func count() -> Int {
        lock.lock()
        defer { lock.unlock() }
        return bindings.count
    }

    private func pruneLocked(now current: Date) {
        let expired = bindings.values
            .filter { current > $0.expiresAt }
            .map(\.token)
        for token in expired {
            bindings.removeValue(forKey: token)
        }
        order.removeAll { expired.contains($0) }
    }
}
