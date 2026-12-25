import CoreGraphics
import Foundation
#if canImport(IOKit)
import IOKit
#endif

public enum SessionBlock: Equatable, Sendable {
    case noSession
    case notOnConsole
    case locked

    public var reason: String {
        switch self {
        case .noSession: return "no-session"
        case .notOnConsole: return "not-on-console"
        case .locked: return "locked"
        }
    }

    public var message: String {
        switch self {
        case .noSession:
            return "no login session on screen; start the helper from the signed-in desktop"
        case .notOnConsole:
            return "this user's session is not on screen (another user is switched in)"
        case .locked:
            return "the Mac's screen is locked"
        }
    }
}

/// Pure session-state decision, injectable for tests. Any source saying
/// "locked" or "not on console" wins; an unknown/missing session is no-session.
public enum SessionGate {
    public static let lockedKey = "CGSSessionScreenIsLocked"
    public static let onConsoleKey = "kCGSSessionOnConsoleKey"
    public static let userIDKey = "kCGSSessionUserIDKey"

    public static func block(
        session: [String: Any]?,
        consoleLocked: Bool?,
        consoleUsers: [[String: Any]]?,
        uid: UInt32
    ) -> SessionBlock? {
        guard let session else { return .noSession }
        if let on = flag(session[onConsoleKey]), !on { return .notOnConsole }
        if flag(session[lockedKey]) == true { return .locked }
        if let mine = consoleUsers?.first(where: { number(of: $0[userIDKey]) == Int(uid) }) {
            if let on = flag(mine[onConsoleKey]), !on { return .notOnConsole }
            if flag(mine[lockedKey]) == true { return .locked }
        }
        if consoleLocked == true { return .locked }
        return nil
    }

    static func flag(_ value: Any?) -> Bool? {
        if let bool = value as? Bool { return bool }
        if let number = value as? NSNumber { return number.boolValue }
        return nil
    }

    static func number(of value: Any?) -> Int? {
        if let int = value as? Int { return int }
        if let number = value as? NSNumber { return number.intValue }
        return nil
    }
}

public struct SessionStatus: Equatable, Sendable {
    public let block: SessionBlock?
    public var reason: String { block?.reason ?? "active" }
    public var message: String? { block?.message }

    public init(block: SessionBlock?) {
        self.block = block
    }
}

public protocol SessionProbing {
    func current() -> SessionStatus
}

public struct SystemSessionProbe: SessionProbing {
    public init() {}

    public func current() -> SessionStatus {
        let session = CGSessionCopyCurrentDictionary() as? [String: Any]
        var consoleLocked: Bool?
        var consoleUsers: [[String: Any]]?
        #if canImport(IOKit)
        let root = IORegistryGetRootEntry(kIOMainPortDefault)
        if root != 0 {
            if let value = IORegistryEntryCreateCFProperty(
                root, "IOConsoleLocked" as CFString, kCFAllocatorDefault, 0
            )?.takeRetainedValue() as? NSNumber {
                consoleLocked = value.boolValue
            }
            if let value = IORegistryEntryCreateCFProperty(
                root, "IOConsoleUsers" as CFString, kCFAllocatorDefault, 0
            )?.takeRetainedValue() as? [[String: Any]] {
                consoleUsers = value
            }
        }
        #endif
        return SessionStatus(
            block: SessionGate.block(
                session: session, consoleLocked: consoleLocked,
                consoleUsers: consoleUsers, uid: UInt32(getuid())
            )
        )
    }
}
