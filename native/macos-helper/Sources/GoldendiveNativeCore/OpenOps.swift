import Foundation

/// Implementation of the `open` op (scope C-04 / SD-44): app, folder/file or
/// http/https/mailto URL. Other URL schemes are refused before any launch.
public struct OpenOps {
    /// Known browser bundle ids used for bounded web-open readback.
    public static let browserBundleIDs: Set<String> = [
        "com.apple.safari",
        "com.apple.safaritechnologypreview",
        "com.google.chrome",
        "com.google.chrome.canary",
        "org.chromium.chromium",
        "com.microsoft.edgemac",
        "com.brave.browser",
        "org.mozilla.firefox",
        "com.operasoftware.opera",
        "com.vivaldi.vivaldi",
        "com.kagi.kagim",
        "company.thebrowser.browser",
        "ai.perplexity.comet"
    ]
    /// 16 polls with 15 gaps of 100 ms => at most ~1.5 s of readback wait.
    public static let readbackPolls = 16
    public static let readbackIntervalMs = 100

    private let apps: RunningApps
    private let backend: OpenBackend
    private let locator: AppLocator

    public init(
        apps: RunningApps = SystemRunningApps(),
        backend: OpenBackend = SystemOpenBackend(),
        locator: AppLocator = SystemAppLocator()
    ) {
        self.apps = apps
        self.backend = backend
        self.locator = locator
    }

    public func handleOpen(id: UInt64, fields: [String: Any]) -> Reply {
        do {
            let raw = try Self.targetField(fields)
            let target = try OpenTarget.parse(raw)
            let display = HelperText.sanitize(
                raw.trimmingCharacters(in: .whitespaces), limit: OpenTarget.maxChars
            )
            switch target {
            case .url(let url, let scheme):
                return try openURL(id: id, url: url, scheme: scheme, display: display)
            case .filesystem(let path, let kind):
                guard backend.openPath(path) else {
                    throw HelperOpError.failed(
                        "could not open path: \(HelperText.sanitize(path, limit: 80))"
                    )
                }
                return Reply.success(id: id, payload: [
                    "opened": true,
                    "kind": kind,
                    "target": display
                ])
            case .app(let query):
                return try openApp(id: id, query: query, display: display)
            }
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return HelperOpError.failed("open failed").reply(id: id)
        }
    }

    private func openURL(id: UInt64, url: URL, scheme: String, display: String) throws -> Reply {
        let previous = backend.frontmost()?.bundleID
        guard backend.open(url: url) else {
            throw HelperOpError.failed("could not open URL: \(display)")
        }
        let verified = (scheme == "http" || scheme == "https")
            ? waitForBrowserReadback(previous: previous)
            : false
        return Reply.success(id: id, payload: [
            "opened": true,
            "kind": "url",
            "target": display,
            "verified": verified
        ])
    }

    private func openApp(id: UInt64, query: String, display: String) throws -> Reply {
        switch apps.resolve(query: query) {
        case .found(let resolved):
            let info = apps.info(pid: resolved.pid)
            guard backend.openApplication(path: info?.path, pid: resolved.pid) else {
                throw HelperOpError.failed(
                    "could not open application: \(HelperText.sanitize(resolved.name, limit: 80))"
                )
            }
            var payload: [String: Any] = [
                "opened": true,
                "kind": "app",
                "target": display,
                "app": HelperText.sanitize(resolved.name, limit: 120),
                "pid": Int(resolved.pid)
            ]
            if let bundleID = resolved.bundleID {
                payload["bundle_id"] = HelperText.sanitize(bundleID, limit: 120)
            }
            return Reply.success(id: id, payload: payload)
        case .notFound:
            return try openNonRunningApp(id: id, query: query, display: display)
        case .ambiguous(let count):
            throw HelperOpError.ambiguous(query, count)
        }
    }

    /// Resolves and launches an app that is not currently running (bundle id,
    /// `.app` path or plain name under the Applications folders). Protected
    /// system apps are still launched through `NSWorkspace`, matching how a
    /// running app is activated; quit's protected denylist is unchanged.
    private func openNonRunningApp(id: UInt64, query: String, display: String) throws -> Reply {
        switch locator.locate(query: query) {
        case .found(let located):
            guard backend.launchApplication(path: located.path) else {
                throw HelperOpError.failed(
                    "could not open application: \(HelperText.sanitize(located.name, limit: 80))"
                )
            }
            var payload: [String: Any] = [
                "opened": true,
                "kind": "app",
                "target": display,
                "app": HelperText.sanitize(located.name, limit: 120),
                "path": HelperText.sanitize(located.path, limit: 240),
                "launched": true,
                "state": "launched"
            ]
            if let bundleID = located.bundleID {
                payload["bundle_id"] = HelperText.sanitize(bundleID, limit: 120)
            }
            return Reply.success(id: id, payload: payload)
        case .notFound:
            throw HelperOpError.notFound(
                "application, file or folder not found: \(HelperText.sanitize(query, limit: 80))"
            )
        case .ambiguous(let count):
            throw HelperOpError.ambiguous(query, count)
        }
    }

    private func waitForBrowserReadback(previous: String?) -> Bool {
        for attempt in 0..<Self.readbackPolls {
            if let current = backend.frontmost()?.bundleID?.lowercased() {
                if Self.browserBundleIDs.contains(current) { return true }
                if let previous, current != previous.lowercased() { return true }
            }
            if attempt < Self.readbackPolls - 1 {
                backend.pause(milliseconds: Self.readbackIntervalMs)
            }
        }
        return false
    }

    private static func targetField(_ fields: [String: Any]) throws -> String {
        let raw: Any?
        if let target = fields["target"], !(target is NSNull) {
            raw = target
        } else if let text = fields["text"], !(text is NSNull) {
            raw = text
        } else {
            raw = nil
        }
        guard let raw else {
            throw HelperOpError.invalidArgs("open requires a non-empty string 'target'")
        }
        guard let string = raw as? String else {
            throw HelperOpError.invalidArgs("open target must be a non-empty string")
        }
        return string
    }
}
