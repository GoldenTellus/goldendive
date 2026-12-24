import AppKit
import Foundation

public struct AXResolvedApp: Equatable, Sendable {
    public var pid: pid_t
    public var name: String
    public var bundleID: String?

    public init(pid: pid_t, name: String, bundleID: String?) {
        self.pid = pid
        self.name = name
        self.bundleID = bundleID
    }
}

public struct AXAppCandidate: Equatable, Sendable {
    public var pid: pid_t
    public var name: String
    public var displayName: String
    public var bundleID: String?

    public init(pid: pid_t, name: String, displayName: String = "", bundleID: String? = nil) {
        self.pid = pid
        self.name = name
        self.displayName = displayName
        self.bundleID = bundleID
    }
}

public enum AXAppResolution: Equatable, Sendable {
    case found(AXResolvedApp)
    case notFound
    case ambiguous(Int)
}

/// Pure, testable app selection over already-enumerated running applications.
/// Matching is exact bundle id first, then exact case-insensitive localized/display name.
/// Zero matches -> notFound; multiple PIDs -> ambiguous (fail closed, never guess).
public enum AXAppSelection {
    public static func resolve(query: String, candidates: [AXAppCandidate]) -> AXAppResolution {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return .notFound }
        let byBundle = candidates.filter { $0.bundleID == trimmed }
        if !byBundle.isEmpty { return pick(byBundle, query: trimmed) }
        let lower = trimmed.lowercased()
        let byName = candidates.filter { candidate in
            [candidate.name, candidate.displayName].contains { value in
                !value.isEmpty && value.lowercased() == lower
            }
        }
        return pick(byName, query: trimmed)
    }

    private static func pick(_ matches: [AXAppCandidate], query: String) -> AXAppResolution {
        var seen = Set<pid_t>()
        let unique = matches.filter { seen.insert($0.pid).inserted }
        switch unique.count {
        case 0:
            return .notFound
        case 1:
            let candidate = unique[0]
            let name = !candidate.name.isEmpty
                ? candidate.name
                : (!candidate.displayName.isEmpty ? candidate.displayName : query)
            return .found(
                AXResolvedApp(pid: candidate.pid, name: name, bundleID: candidate.bundleID)
            )
        default:
            return .ambiguous(unique.count)
        }
    }
}

public protocol AXAppResolving {
    func resolve(query: String) -> AXAppResolution
}

/// Resolves a running app from `NSRunningApplication` (bundle id or localized name).
/// Only enumerates running apps: it never launches or activates anything.
public struct SystemAXAppResolver: AXAppResolving {
    public init() {}

    public func resolve(query: String) -> AXAppResolution {
        let candidates = NSWorkspace.shared.runningApplications.map { app in
            AXAppCandidate(
                pid: app.processIdentifier,
                name: app.localizedName ?? "",
                displayName: SystemAXAppResolver.bundleDisplayName(app),
                bundleID: app.bundleIdentifier
            )
        }
        return AXAppSelection.resolve(query: query, candidates: candidates)
    }

    static func bundleDisplayName(_ app: NSRunningApplication) -> String {
        guard let url = app.bundleURL,
              let info = Bundle(url: url)?.infoDictionary else { return "" }
        if let display = info["CFBundleDisplayName"] as? String, !display.isEmpty {
            return display
        }
        if let name = info["CFBundleName"] as? String, !name.isEmpty {
            return name
        }
        return ""
    }
}
