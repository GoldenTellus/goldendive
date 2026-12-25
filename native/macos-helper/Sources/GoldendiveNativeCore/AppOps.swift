import CoreGraphics
import Foundation

public struct AppOps {
    private let apps: RunningApps
    private let windows: WindowListing
    private let terminator: AppTerminator
    private let selfPID: pid_t

    public init(
        apps: RunningApps = SystemRunningApps(),
        windows: WindowListing = SystemWindowListing(),
        terminator: AppTerminator = SystemAppTerminator(),
        selfPID: pid_t = getpid()
    ) {
        self.apps = apps
        self.windows = windows
        self.terminator = terminator
        self.selfPID = selfPID
    }

    public func handlePid(id: UInt64, fields: [String: Any]) -> Reply {
        do {
            if fields["app"] != nil {
                let app = try HelperOpError.requireApp(fields, using: apps)
                var payload: [String: Any] = [
                    "pid": Int(app.pid),
                    "app": HelperText.sanitize(app.name, limit: 120)
                ]
                if let bundleID = app.bundleID { payload["bundle_id"] = bundleID }
                payload["frontmost"] = apps.frontmost()?.pid == app.pid
                return Reply.success(id: id, payload: payload)
            }
            guard let front = apps.frontmost() else {
                throw HelperOpError.failed("no frontmost application is available")
            }
            var payload: [String: Any] = [
                "pid": Int(front.pid),
                "app": HelperText.sanitize(front.name, limit: 120),
                "frontmost": true
            ]
            if let bundleID = front.bundleID { payload["bundle_id"] = bundleID }
            return Reply.success(id: id, payload: payload)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return HelperOpError.failed("pid lookup failed").reply(id: id)
        }
    }

    public func handleWindows(id: UInt64, fields: [String: Any]) -> Reply {
        do {
            let includeAll = JSONSupport.bool(fields["all"]) ?? false
            let onscreenOnly = JSONSupport.bool(fields["onscreen"]) ?? true
            var filterPID: pid_t?
            if fields["app"] != nil {
                filterPID = try HelperOpError.requireApp(fields, using: apps).pid
            }
            let listed = windows.windows(onScreenOnly: onscreenOnly)
            let filtered = listed.filter { window in
                if let filterPID, window.pid != filterPID { return false }
                if !includeAll {
                    guard window.layer == 0,
                          window.frame.width >= 50, window.frame.height >= 50 else { return false }
                }
                return true
            }
            return Reply.success(id: id, payload: [
                "windows": filtered.map { $0.jsonObject() },
                "count": filtered.count,
                "onscreen": onscreenOnly,
                "coordinate_space": "global points, top-left origin"
            ])
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return HelperOpError.failed("window listing failed").reply(id: id)
        }
    }

    public func handleWindow(id: UInt64, fields: [String: Any]) -> Reply {
        do {
            let explicitID = JSONSupport.uint32(fields["window_id"])
                ?? JSONSupport.uint32(fields["window"])
                ?? JSONSupport.uint32(fields["wid"])
            if fields["window_id"] != nil || fields["window"] != nil || fields["wid"] != nil,
               explicitID == nil {
                throw HelperOpError.invalidArgs("window id must be a non-negative integer")
            }
            var app: AppInfo?
            if fields["app"] != nil {
                app = try HelperOpError.requireApp(fields, using: apps)
            }
            let window: WindowInfo
            if let explicitID {
                guard let found = windows.window(id: explicitID) else {
                    throw HelperOpError.notFound("window \(explicitID) is not available")
                }
                if let app, found.pid != app.pid {
                    throw HelperOpError.notFound("window \(explicitID) does not belong to \(app.name)")
                }
                window = found
            } else {
                let target = try app ?? apps.frontmost().map {
                    AppInfo(pid: $0.pid, name: $0.name, bundleID: $0.bundleID, path: $0.path)
                } ?? {
                    throw HelperOpError.notFound("no frontmost application")
                }()
                guard let found = windows.mainWindow(pid: target.pid, appHint: target.name) else {
                    throw HelperOpError.notFound("no window for \(target.name)")
                }
                window = found
            }
            var payload = window.jsonObject()
            payload["app"] = window.app.isEmpty ? (app?.name ?? "") : window.app
            return Reply.success(id: id, payload: payload)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return HelperOpError.failed("window query failed").reply(id: id)
        }
    }

    public func handleQuit(id: UInt64, fields: [String: Any]) -> Reply {
        do {
            guard let raw = fields["app"] as? String,
                  !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("quit requires a non-empty string 'app'")
            }
            let query = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            let timeoutMs: Int
            if let rawTimeout = fields["timeout_ms"], rawTimeout is NSNull == false {
                guard let value = JSONSupport.int(rawTimeout), value > 0 else {
                    throw HelperOpError.invalidArgs("timeout_ms must be a positive integer")
                }
                timeoutMs = min(max(value, 500), 15_000)
            } else {
                timeoutMs = 5_000
            }
            let resolved = apps.resolve(query: query)
            guard case .found(let app) = resolved else {
                switch resolved {
                case .notFound:
                    return Reply.success(id: id, payload: [
                        "state": "not-running",
                        "app": HelperText.sanitize(query, limit: 80)
                    ])
                case .ambiguous(let count):
                    throw HelperOpError.ambiguous(query, count)
                default:
                    throw HelperOpError.failed("app resolution failed")
                }
            }
            let info = AppInfo(pid: app.pid, name: app.name, bundleID: app.bundleID)
            if AppOps.isProtected(info, selfPID: selfPID) {
                throw HelperOpError.denied("\(app.name) is part of macOS or the helper and is not quit")
            }
            guard terminator.requestTerminate(pid: app.pid) else {
                if terminator.isRunning(pid: app.pid) {
                    throw HelperOpError.failed("\(app.name) refused to quit")
                }
                return Reply.success(id: id, payload: [
                    "state": "quit", "app": HelperText.sanitize(app.name, limit: 120),
                    "pid": Int(app.pid)
                ])
            }
            let deadline = Date().addingTimeInterval(Double(timeoutMs) / 1000)
            while terminator.isRunning(pid: app.pid), Date() < deadline {
                terminator.pause(milliseconds: 100)
            }
            let state = terminator.isRunning(pid: app.pid) ? "running" : "quit"
            return Reply.success(id: id, payload: [
                "state": state,
                "app": HelperText.sanitize(app.name, limit: 120),
                "name": HelperText.sanitize(app.name, limit: 120),
                "pid": Int(app.pid),
                "timeout_ms": timeoutMs
            ])
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return HelperOpError.failed("quit failed").reply(id: id)
        }
    }

    static func isProtected(_ app: AppInfo, selfPID: pid_t) -> Bool {
        if app.pid == selfPID { return true }
        let bundles: Set<String> = [
            "com.apple.finder", "com.apple.dock", "com.apple.loginwindow",
            "com.apple.systemuiserver", "com.apple.controlcenter",
            "com.apple.notificationcenterui", "com.apple.windowmanager"
        ]
        if let bundleID = app.bundleID?.lowercased(), bundles.contains(bundleID) {
            return true
        }
        let names = Set(["finder", "dock", "loginwindow", "systemuiserver", "control center",
                         "notification center", "windowmanager"])
        return names.contains(app.name.lowercased())
    }
}
