import CoreGraphics
import Foundation

public enum InputRequest {
    public static func route(_ fields: [String: Any]) throws -> InputRoute {
        guard let raw = fields["route"] else { return .background }
        guard let string = raw as? String else {
            throw HelperOpError.invalidArgs("route must be a string")
        }
        switch string.lowercased() {
        case "background", "public": return .background
        case "foreground", "hid", "front": return .foreground
        case "skylight":
            throw HelperOpError.unsupported(
                "skylight route is not implemented in the public-API helper"
            )
        default:
            throw HelperOpError.invalidArgs("unknown route: \(HelperText.sanitize(string, limit: 32))")
        }
    }

    public static func modifiers(_ fields: [String: Any]) throws -> UInt64 {
        guard let raw = fields["modifiers"] else { return 0 }
        guard let names = JSONSupport.stringArray(raw) else {
            throw HelperOpError.invalidArgs("modifiers must be an array of strings")
        }
        guard let flags = KeyMapping.modifierFlags(names) else {
            throw HelperOpError.invalidArgs("modifiers contain an unknown modifier")
        }
        return flags.rawValue
    }

    public static func button(_ fields: [String: Any]) throws -> MouseButtonKind {
        guard let raw = fields["button"] else { return .left }
        guard let string = raw as? String, let button = MouseButtonKind.parse(string) else {
            throw HelperOpError.invalidArgs("button must be left, right or middle")
        }
        return button
    }

    public static func count(_ fields: [String: Any]) throws -> Int {
        guard let raw = fields["count"] else { return 1 }
        guard let value = JSONSupport.int(raw), value >= 1, value <= 10 else {
            throw HelperOpError.invalidArgs("count must be an integer between 1 and 10")
        }
        return value
    }

    public static func holdMs(_ fields: [String: Any]) throws -> Int {
        guard let raw = fields["hold_ms"] else { return MousePlan.defaultHoldMs }
        guard let value = JSONSupport.int(raw), value >= 0, value <= MousePlan.maxHoldMs else {
            throw HelperOpError.invalidArgs("hold_ms must be an integer between 0 and 5000")
        }
        return value
    }

    public static func windowID(_ fields: [String: Any]) throws -> UInt32? {
        let keys = ["window", "window_id", "wid"]
        for key in keys {
            guard let raw = fields[key] else { continue }
            guard let value = JSONSupport.uint32(raw) else {
                throw HelperOpError.invalidArgs("\(key) must be a non-negative integer")
            }
            return value
        }
        return nil
    }

    public static func size(_ fields: [String: Any]) throws -> CGSize? {
        guard let raw = fields["size"] else { return nil }
        guard let size = JSONSupport.size(raw), size.width > 0, size.height > 0 else {
            throw HelperOpError.invalidArgs("size must be [width, height] or {width, height}")
        }
        return size
    }

    public static func windowAndSize(
        app: AppInfo, fields: [String: Any], windows: WindowListing
    ) throws -> (window: WindowInfo?, size: CGSize?) {
        let explicitID = try windowID(fields)
        let size = try size(fields)
        if let explicitID {
            guard let window = windows.window(id: explicitID) else {
                throw HelperOpError.notFound("window \(explicitID) is gone; take a new screenshot")
            }
            return (window, size)
        }
        let window = windows.mainWindow(pid: app.pid, appHint: app.name)
        return (window, size)
    }

    public static func resolveGlobalPoint(
        _ point: CGPoint, app: AppInfo, fields: [String: Any], windows: WindowListing
    ) throws -> (point: CGPoint, window: WindowInfo?) {
        let resolved = try windowAndSize(app: app, fields: fields, windows: windows)
        if let size = resolved.size {
            guard let window = resolved.window else {
                throw HelperOpError.notFound("no window for \(app.name)")
            }
            let global = InputCoordinates.resolveGlobalPoint(
                point: point, windowFrame: window.frame, frameSize: size
            )
            return (global, window)
        }
        return (point, resolved.window)
    }

    public static func window(
        containing point: CGPoint, app: AppInfo, fields: [String: Any], windows: WindowListing
    ) -> WindowInfo? {
        if let explicitID = try? windowID(fields),
           let window = windows.window(id: explicitID) {
            return window
        }
        let candidates = windows.windows(onScreenOnly: false).filter {
            $0.pid == app.pid && $0.frame.contains(point)
        }
        if let match = candidates.first(where: { $0.layer == 0 && $0.onscreen })
            ?? candidates.first(where: { $0.layer == 0 })
            ?? candidates.first {
            return match
        }
        return windows.mainWindow(pid: app.pid, appHint: app.name)
    }
}
