public struct ResetSummary: Equatable {
    public let clearedRequests: UInt64
    public let clearedAuthFailures: UInt64
    public let resetCount: UInt64
}

/// Minimal in-memory helper state. The scaffold holds no OS handles, AX tables,
/// or capture buffers yet; `reset` clears these transient counters so that future
/// caches/registries can be registered here without changing the protocol.
public struct HelperState {
    public private(set) var requestsSinceReset: UInt64 = 0
    public private(set) var authFailuresSinceReset: UInt64 = 0
    public private(set) var resetCount: UInt64 = 0

    public init() {}

    public mutating func noteRequest() {
        requestsSinceReset &+= 1
    }

    public mutating func noteAuthFailure() {
        authFailuresSinceReset &+= 1
    }

    /// Clears transient counters and returns what was cleared. `resetCount` is
    /// a cumulative counter retained to confirm resets happened.
    public mutating func reset() -> ResetSummary {
        let nextResetCount = resetCount &+ 1
        let summary = ResetSummary(
            clearedRequests: requestsSinceReset,
            clearedAuthFailures: authFailuresSinceReset,
            resetCount: nextResetCount
        )
        requestsSinceReset = 0
        authFailuresSinceReset = 0
        resetCount = nextResetCount
        return summary
    }
}
