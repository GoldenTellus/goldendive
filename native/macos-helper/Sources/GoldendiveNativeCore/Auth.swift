import Foundation

/// Request authentication for the JSONL helper.
///
/// The token comes from the `GOLDENDIVE_HELPER_TOKEN` environment variable only.
/// It is never accepted from argv and never logged. An absent or empty variable
/// is allowed only for local stdio development mode; AF_UNIX socket mode rejects
/// it before binding (`isRequired == false`).
public struct HelperAuth {
    public static let tokenEnvironmentKey = "GOLDENDIVE_HELPER_TOKEN"
    public static let socketTokenRequiredMessage =
        "socket mode requires \(tokenEnvironmentKey); refusing unauthenticated socket"

    private let tokenBytes: [UInt8]?

    public init(token: String?) {
        if let token, !token.isEmpty {
            self.tokenBytes = Array(token.utf8)
        } else {
            self.tokenBytes = nil
        }
    }

    public var isRequired: Bool {
        tokenBytes != nil
    }

    public static func fromEnvironment(
        _ environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> HelperAuth {
        HelperAuth(token: environment[tokenEnvironmentKey])
    }

    /// When a token is configured, every request must present the exact token.
    /// When no token is configured, requests pass (development mode).
    public func verify(_ provided: String?) -> Bool {
        guard let expected = tokenBytes else { return true }
        guard let provided else { return false }
        return HelperAuth.constantTimeEquals(expected, Array(provided.utf8))
    }

    /// Compare UTF-8 byte arrays without an early exit on byte mismatch.
    /// Length differences are folded into the accumulator rather than returned early.
    public static func constantTimeEquals(_ lhs: [UInt8], _ rhs: [UInt8]) -> Bool {
        let count = max(lhs.count, rhs.count)
        var diff = lhs.count ^ rhs.count
        for index in 0..<count {
            let left = index < lhs.count ? lhs[index] : 0
            let right = index < rhs.count ? rhs[index] : 0
            diff |= Int(left ^ right)
        }
        return diff == 0
    }
}
