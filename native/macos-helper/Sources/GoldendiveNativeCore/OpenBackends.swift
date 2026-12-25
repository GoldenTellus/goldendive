import AppKit
import Foundation

/// Injectable side effects for the `open` op (scope C-04 / SD-44).
/// Tests use a stub so no app, file or URL is ever launched.
public protocol OpenBackend {
    func open(url: URL) -> Bool
    func openPath(_ path: String) -> Bool
    func openApplication(path: String?, pid: pid_t) -> Bool
    func launchApplication(path: String) -> Bool
    func frontmost() -> AppInfo?
    func pause(milliseconds: Int)
}

public struct SystemOpenBackend: OpenBackend {
    public init() {}

    public func open(url: URL) -> Bool {
        NSWorkspace.shared.open(url)
    }

    public func openPath(_ path: String) -> Bool {
        NSWorkspace.shared.open(URL(fileURLWithPath: path))
    }

    public func openApplication(path: String?, pid: pid_t) -> Bool {
        if let running = NSRunningApplication(processIdentifier: pid),
           running.activate(options: [.activateAllWindows]) {
            return true
        }
        guard let path, !path.isEmpty else { return false }
        let expanded = (path as NSString).expandingTildeInPath
        guard FileManager.default.fileExists(atPath: expanded) else { return false }
        return NSWorkspace.shared.open(URL(fileURLWithPath: expanded))
    }

    public func launchApplication(path: String) -> Bool {
        let expanded = (path as NSString).expandingTildeInPath
        guard FileManager.default.fileExists(atPath: expanded) else { return false }
        return NSWorkspace.shared.open(URL(fileURLWithPath: expanded))
    }

    public func frontmost() -> AppInfo? {
        guard let app = NSWorkspace.shared.frontmostApplication else { return nil }
        let name = app.localizedName?.isEmpty == false
            ? app.localizedName!
            : (app.bundleIdentifier ?? "pid \(app.processIdentifier)")
        return AppInfo(
            pid: app.processIdentifier,
            name: name,
            bundleID: app.bundleIdentifier,
            path: app.bundleURL?.path
        )
    }

    public func pause(milliseconds: Int) {
        usleep(useconds_t(max(0, milliseconds) * 1000))
    }
}

/// A non-running application bundle resolved by [`AppLocator`].
public struct LocatedApp: Equatable, Sendable {
    public let name: String
    public let bundleID: String?
    public let path: String

    public init(name: String, bundleID: String?, path: String) {
        self.name = name
        self.bundleID = bundleID
        self.path = path
    }
}

public enum AppLocationResult: Equatable, Sendable {
    case found(LocatedApp)
    case notFound
    case ambiguous(Int)
}

/// Injectable lookup for non-running app bundles (scope C-04): bundle id,
/// `.app` path or case-insensitive name under the standard Applications folders.
/// Only real `.app` bundles (directory with a readable `Contents/Info.plist`)
/// are ever resolved; missing or ambiguous results fail closed.
public protocol AppLocator {
    func locate(query: String) -> AppLocationResult
}

public struct SystemAppLocator: AppLocator {
    public static var defaultSearchRoots: [String] {
        [
            "/Applications",
            "/System/Applications",
            (NSHomeDirectory() as NSString).appendingPathComponent("Applications")
        ]
    }
    /// Directory search is bounded to one level of intermediate folders so
    /// `/Applications/Utilities/Foo.app` and `/System/Applications/Utilities/Foo.app`
    /// are found without walking the whole filesystem.
    public static let maxDepth = 2

    private let searchRoots: [String]
    private let fileManager: FileManager
    private let bundleIDLookup: (String) -> URL?

    public init(
        searchRoots: [String] = SystemAppLocator.defaultSearchRoots,
        fileManager: FileManager = .default,
        bundleIDLookup: @escaping (String) -> URL? = {
            NSWorkspace.shared.urlForApplication(withBundleIdentifier: $0)
        }
    ) {
        self.searchRoots = searchRoots
        self.fileManager = fileManager
        self.bundleIDLookup = bundleIDLookup
    }

    public func locate(query: String) -> AppLocationResult {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return .notFound }
        let expanded = (trimmed as NSString).expandingTildeInPath
        if Self.looksLikePath(trimmed) || Self.looksLikePath(expanded) {
            return locateAppPath(expanded)
        }
        if let bundleResult = locateByBundleID(trimmed) {
            return bundleResult
        }
        return locateByName(trimmed)
    }

    private func locateByBundleID(_ query: String) -> AppLocationResult? {
        guard Self.looksLikeBundleIdentifier(query),
              let url = bundleIDLookup(query) else { return nil }
        let appURL = url.standardizedFileURL
        guard isAppBundle(appURL) else { return nil }
        return .found(locatedApp(from: appURL, fallbackName: query))
    }

    private func locateAppPath(_ path: String) -> AppLocationResult {
        let url = URL(fileURLWithPath: path).standardizedFileURL
        guard isAppBundle(url) else { return .notFound }
        let fallback = url.deletingPathExtension().lastPathComponent
        return .found(locatedApp(from: url, fallbackName: fallback))
    }

    private func locateByName(_ query: String) -> AppLocationResult {
        let lower = query.lowercased()
        let baseQuery = lower.hasSuffix(".app") ? String(lower.dropLast(4)) : lower
        var matches: [LocatedApp] = []
        var seen = Set<String>()
        for root in searchRoots {
            let rootPath = (root as NSString).expandingTildeInPath
            let rootURL = URL(fileURLWithPath: rootPath, isDirectory: true)
            for entry in directoryEntries(rootURL) {
                collectMatches(
                    in: entry, depth: 1, lower: lower, baseQuery: baseQuery,
                    matches: &matches, seen: &seen
                )
            }
        }
        switch matches.count {
        case 0:
            return .notFound
        case 1:
            return .found(matches[0])
        default:
            return .ambiguous(matches.count)
        }
    }

    private func collectMatches(
        in url: URL,
        depth: Int,
        lower: String,
        baseQuery: String,
        matches: inout [LocatedApp],
        seen: inout Set<String>
    ) {
        guard depth <= Self.maxDepth, isDirectory(url) else { return }
        if url.pathExtension.lowercased() == "app" {
            guard isAppBundle(url) else { return }
            guard let candidate = matchingCandidate(url, lower: lower, baseQuery: baseQuery) else {
                return
            }
            let identity = url.resolvingSymlinksInPath().standardizedFileURL.path.lowercased()
            if seen.insert(identity).inserted {
                matches.append(candidate)
            }
            return
        }
        guard depth < Self.maxDepth else { return }
        for child in directoryEntries(url) {
            collectMatches(
                in: child, depth: depth + 1, lower: lower, baseQuery: baseQuery,
                matches: &matches, seen: &seen
            )
        }
    }

    /// Uses `contentsOfDirectory(atPath:)` so symlinked bundles (for example
    /// `/Applications/Safari.app` on recent macOS) are not filtered out the way
    /// `.skipsHiddenFiles` drops symlinks; hidden dotfiles are skipped manually.
    private func directoryEntries(_ url: URL) -> [URL] {
        guard let names = try? fileManager.contentsOfDirectory(atPath: url.path) else {
            return []
        }
        return names.filter { !$0.hasPrefix(".") }
            .map { url.appendingPathComponent($0) }
    }

    private func matchingCandidate(
        _ url: URL, lower: String, baseQuery: String
    ) -> LocatedApp? {
        let info = Bundle(url: url)?.infoDictionary
        let candidate = locatedApp(
            from: url, fallbackName: url.deletingPathExtension().lastPathComponent
        )
        var names: Set<String> = [
            url.lastPathComponent.lowercased(),
            url.deletingPathExtension().lastPathComponent.lowercased(),
            candidate.name.lowercased()
        ]
        for key in ["CFBundleDisplayName", "CFBundleName", "CFBundleExecutable"] {
            if let value = info?[key] as? String, !value.isEmpty {
                names.insert(value.lowercased())
            }
        }
        return names.contains(lower) || names.contains(baseQuery) ? candidate : nil
    }

    private func locatedApp(from url: URL, fallbackName: String) -> LocatedApp {
        let bundle = Bundle(url: url)
        let info = bundle?.infoDictionary
        let display = Self.nonEmpty(info?["CFBundleDisplayName"] as? String)
        let bundleName = Self.nonEmpty(info?["CFBundleName"] as? String)
        let filename = url.deletingPathExtension().lastPathComponent
        let name = display ?? bundleName
            ?? (filename.isEmpty ? fallbackName : filename)
        let bundleID = Self.nonEmpty(info?["CFBundleIdentifier"] as? String)
            ?? Self.nonEmpty(bundle?.bundleIdentifier)
        return LocatedApp(
            name: name,
            bundleID: bundleID,
            path: url.standardizedFileURL.path
        )
    }

    private func isDirectory(_ url: URL) -> Bool {
        var isDir: ObjCBool = false
        guard fileManager.fileExists(atPath: url.path, isDirectory: &isDir) else { return false }
        return isDir.boolValue
    }

    /// A `.app` directory counts only when it carries a readable Info.plist.
    private func isAppBundle(_ url: URL) -> Bool {
        guard url.pathExtension.lowercased() == "app", isDirectory(url) else { return false }
        let plist = url.appendingPathComponent("Contents/Info.plist")
        guard fileManager.fileExists(atPath: plist.path) else { return false }
        return Bundle(url: url)?.infoDictionary != nil
    }

    private static func nonEmpty(_ value: String?) -> String? {
        guard let value, !value.isEmpty else { return nil }
        return value
    }

    private static func looksLikePath(_ value: String) -> Bool {
        value.contains("/") || value.hasPrefix("~") || value.hasPrefix(".")
    }

    private static func looksLikeBundleIdentifier(_ query: String) -> Bool {
        guard query.contains("."), !query.contains("/"), !query.hasPrefix("."),
              !query.hasSuffix("."), !query.contains(".."),
              !query.contains(where: { $0.isWhitespace }) else { return false }
        let allowed = CharacterSet(charactersIn:
            "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.-")
        return query.unicodeScalars.allSatisfy { allowed.contains($0) }
    }
}
