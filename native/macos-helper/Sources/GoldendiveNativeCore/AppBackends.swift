import AppKit
import CoreGraphics
import Foundation

public struct AppInfo: Equatable, Sendable {
    public let pid: pid_t
    public let name: String
    public let bundleID: String?
    public let path: String?

    public init(pid: pid_t, name: String, bundleID: String? = nil, path: String? = nil) {
        self.pid = pid
        self.name = name
        self.bundleID = bundleID
        self.path = path
    }
}

public protocol RunningApps {
    func resolve(query: String) -> AXAppResolution
    func frontmost() -> AppInfo?
    func info(pid: pid_t) -> AppInfo?
}

public struct SystemRunningApps: RunningApps {
    public init() {}

    public func resolve(query: String) -> AXAppResolution {
        SystemAXAppResolver().resolve(query: query)
    }

    public func frontmost() -> AppInfo? {
        guard let app = NSWorkspace.shared.frontmostApplication else { return nil }
        return SystemRunningApps.info(for: app)
    }

    public func info(pid: pid_t) -> AppInfo? {
        guard let app = NSRunningApplication(processIdentifier: pid) else { return nil }
        return SystemRunningApps.info(for: app)
    }

    static func info(for app: NSRunningApplication) -> AppInfo {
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
}

public struct WindowInfo: Equatable, Sendable {
    public let id: UInt32
    public let pid: pid_t
    public let app: String
    public let title: String
    public let frame: CGRect
    public let layer: Int
    public let onscreen: Bool
    public let alpha: Double
    public let displayID: UInt32?
    public let scale: Double

    public init(
        id: UInt32, pid: pid_t, app: String, title: String, frame: CGRect,
        layer: Int = 0, onscreen: Bool = true, alpha: Double = 1.0,
        displayID: UInt32? = nil, scale: Double = 1.0
    ) {
        self.id = id
        self.pid = pid
        self.app = app
        self.title = title
        self.frame = frame
        self.layer = layer
        self.onscreen = onscreen
        self.alpha = alpha
        self.displayID = displayID
        self.scale = scale
    }

    public func jsonObject() -> [String: Any] {
        var out: [String: Any] = [
            "id": Int(id),
            "windowId": Int(id),
            "pid": Int(pid),
            "app": app,
            "title": title,
            "x": Double(frame.origin.x),
            "y": Double(frame.origin.y),
            "width": Double(frame.width),
            "height": Double(frame.height),
            "layer": layer,
            "onscreen": onscreen,
            "alpha": alpha,
            "scale": scale
        ]
        if let displayID { out["display_id"] = Int(displayID) }
        return out
    }
}

public protocol WindowListing {
    func windows(onScreenOnly: Bool) -> [WindowInfo]
    func window(id: UInt32) -> WindowInfo?
    func mainWindow(pid: pid_t, appHint: String?) -> WindowInfo?
}

public struct SystemWindowListing: WindowListing {
    private let displays: DisplayCatalog

    public init(displays: DisplayCatalog = SystemDisplayCatalog()) {
        self.displays = displays
    }

    public func windows(onScreenOnly: Bool) -> [WindowInfo] {
        let options: CGWindowListOption = onScreenOnly
            ? [.optionOnScreenOnly, .excludeDesktopElements]
            : [.optionAll, .excludeDesktopElements]
        guard let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID)
            as? [[String: Any]] else { return [] }
        return list.compactMap { SystemWindowListing.parse($0, displays: displays) }
    }

    public func window(id: UInt32) -> WindowInfo? {
        guard let list = CGWindowListCopyWindowInfo([.optionIncludingWindow], id)
            as? [[String: Any]], let entry = list.first else { return nil }
        return SystemWindowListing.parse(entry, displays: displays)
    }

    public func mainWindow(pid: pid_t, appHint: String?) -> WindowInfo? {
        let all = windows(onScreenOnly: false).filter {
            $0.pid == pid && $0.layer == 0 && $0.frame.width > 50 && $0.frame.height > 50
        }
        if let onscreen = all.first(where: { $0.onscreen }) { return onscreen }
        if let first = all.first { return first }
        return nil
    }

    static func parse(_ entry: [String: Any], displays: DisplayCatalog) -> WindowInfo? {
        guard let pid = entry[kCGWindowOwnerPID as String] as? pid_t,
              let number = entry[kCGWindowNumber as String] as? UInt32,
              let boundsDict = entry[kCGWindowBounds as String] as? [String: Any],
              let frame = CGRect(dictionaryRepresentation: boundsDict as CFDictionary) else {
            return nil
        }
        let app = (entry[kCGWindowOwnerName as String] as? String) ?? ""
        let title = (entry[kCGWindowName as String] as? String) ?? ""
        let layer = (entry[kCGWindowLayer as String] as? Int) ?? 0
        let onscreen = (entry[kCGWindowIsOnscreen as String] as? Bool) ?? false
        let alpha = (entry[kCGWindowAlpha as String] as? NSNumber)?.doubleValue ?? 1.0
        let display = displays.displayContaining(frame)
        return WindowInfo(
            id: number,
            pid: pid,
            app: app,
            title: title,
            frame: frame,
            layer: layer,
            onscreen: onscreen,
            alpha: alpha,
            displayID: display?.id,
            scale: display?.scale ?? displays.scaleFactor(for: frame)
        )
    }
}

public protocol AppTerminator {
    func requestTerminate(pid: pid_t) -> Bool
    func isRunning(pid: pid_t) -> Bool
    func pause(milliseconds: Int)
}

public struct SystemAppTerminator: AppTerminator {
    public init() {}

    public func requestTerminate(pid: pid_t) -> Bool {
        guard let app = NSRunningApplication(processIdentifier: pid) else { return false }
        return app.terminate() || app.isTerminated
    }

    public func isRunning(pid: pid_t) -> Bool {
        if kill(pid, 0) == 0 { return true }
        return errno != ESRCH
    }

    public func pause(milliseconds: Int) {
        usleep(useconds_t(max(0, milliseconds) * 1000))
    }
}
