import CoreGraphics
import Foundation

public struct AXResolvedTarget {
    public let captureID: String
    public let table: String
    public let pid: pid_t
    public let index: Int
    public let element: AXLiveElement
}

public enum AXActionMap {
    public static let allowed: Set<String> = [
        "AXPress", "AXConfirm", "AXShowMenu", "AXShowDefaultUI", "AXShowAlternateUI",
        "AXPick", "AXCancel", "AXIncrement", "AXDecrement", "AXOpen", "AXRaise",
        "AXScrollUpByPage", "AXScrollDownByPage", "AXScrollLeftByPage",
        "AXScrollRightByPage", "AXScrollToVisible", "AXFocus"
    ]

    private static let aliases: [String: String] = [
        "press": "AXPress", "axpress": "AXPress", "click": "AXPress",
        "confirm": "AXConfirm", "axconfirm": "AXConfirm",
        "show_menu": "AXShowMenu", "showmenu": "AXShowMenu", "right_click": "AXShowMenu",
        "axshowmenu": "AXShowMenu",
        "show_default_ui": "AXShowDefaultUI", "axshowdefaultui": "AXShowDefaultUI",
        "show_alternate_ui": "AXShowAlternateUI", "axshowalternateui": "AXShowAlternateUI",
        "pick": "AXPick", "axpick": "AXPick", "cancel": "AXCancel", "axcancel": "AXCancel",
        "increment": "AXIncrement", "axincrement": "AXIncrement",
        "decrement": "AXDecrement", "axdecrement": "AXDecrement",
        "open": "AXOpen", "axopen": "AXOpen", "raise": "AXRaise", "axraise": "AXRaise",
        "focus": "AXFocus", "axfocus": "AXFocus",
        "scroll_up": "AXScrollUpByPage", "axscrollupbypage": "AXScrollUpByPage",
        "scroll_down": "AXScrollDownByPage", "axscrolldownbypage": "AXScrollDownByPage",
        "scroll_left": "AXScrollLeftByPage", "axscrollleftbypage": "AXScrollLeftByPage",
        "scroll_right": "AXScrollRightByPage", "axscrollrightbypage": "AXScrollRightByPage",
        "scroll_to_visible": "AXScrollToVisible", "axscrolltovisible": "AXScrollToVisible"
    ]

    public static func canonical(_ raw: String?, default defaultAction: String = "AXPress") -> String? {
        let trimmed = (raw ?? defaultAction).trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { return nil }
        if allowed.contains(trimmed) { return trimmed }
        if let mapped = aliases[trimmed.lowercased()], allowed.contains(mapped) { return mapped }
        return nil
    }
}

public struct AXLiveOps {
    let apps: RunningApps
    let captures: AXCaptureStore
    let live: AXLiveBackend

    public init(apps: RunningApps, captures: AXCaptureStore, live: AXLiveBackend) {
        self.apps = apps
        self.captures = captures
        self.live = live
    }

    public func handleAct(id: UInt64, fields: [String: Any], accessibility: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("act requires a non-empty string 'app'")
            }
            let parsed = try AXLiveOps.parseIndexFields(fields, requireTarget: true)
            guard accessibility else {
                throw HelperOpError.permission("accessibility permission is not granted")
            }
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            let target = try resolveTarget(pid: app.pid, parsed: parsed)
            guard let rawAction = fields["action"] ?? fields["name"] ?? fields["act"] else {
                return try performAct(
                    id: id, app: app, target: target, action: "AXPress"
                )
            }
            guard let actionString = rawAction as? String else {
                throw HelperOpError.invalidArgs("action must be a string")
            }
            guard let action = AXActionMap.canonical(actionString) else {
                throw HelperOpError.invalidArgs(
                    "unknown action: \(HelperText.sanitize(actionString, limit: 40))"
                )
            }
            return try performAct(id: id, app: app, target: target, action: action)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    public func resolveTarget(
        pid: pid_t, fields: [String: Any]
    ) throws -> AXResolvedTarget {
        let parsed = try AXLiveOps.parseIndexFields(fields, requireTarget: true)
        return try resolveTarget(pid: pid, parsed: parsed)
    }

    public func resolveTarget(
        pid: pid_t, parsed: ParsedIndex
    ) throws -> AXResolvedTarget {
        let match = try captures.lookup(
            captureID: parsed.captureID, token: parsed.token, index: parsed.index, pid: pid
        )
        let elements = try live.elements(pid: pid, limits: AXTreeLimits())
        guard match.element.n <= elements.count else {
            throw HelperOpError.stale(
                "element \(match.element.n) is no longer in capture \(match.captureID); take a new ax snapshot"
            )
        }
        let element = elements[match.element.n - 1]
        guard element.matchesSnapshot(match.element) else {
            throw HelperOpError.stale(
                "element \(match.element.n) changed since capture \(match.captureID); take a new ax snapshot"
            )
        }
        guard !element.isSecure else {
            throw HelperOpError.denied("secure fields are never actioned")
        }
        return AXResolvedTarget(
            captureID: match.captureID, table: match.table, pid: match.pid,
            index: match.element.n, element: element
        )
    }

    public func resolveTarget(
        pid: pid_t, tokenOrIndex: Any?, captureID: String?
    ) throws -> AXResolvedTarget {
        var fields: [String: Any] = [:]
        if let captureID { fields["capture_id"] = captureID }
        if let tokenOrIndex {
            fields["target"] = tokenOrIndex
        } else {
            fields["target"] = 0
        }
        return try resolveTarget(pid: pid, fields: fields)
    }

    private func performAct(
        id: UInt64, app: AppInfo, target: AXResolvedTarget, action: String
    ) throws -> Reply {
        let element = target.element
        if element.isMenuBarItem {
            throw HelperOpError.denied(
                "menu bar items are not actioned by act; use a keyboard shortcut"
            )
        }
        if element.isSecure {
            throw HelperOpError.denied("secure fields are never actioned")
        }
        if action == "AXFocus" {
            guard try live.setFocused(element) else {
                throw HelperOpError.failed("element \(target.index) did not accept focus")
            }
            return Reply.success(id: id, payload: [
                "app": app.name, "pid": Int(app.pid), "n": target.index,
                "capture_id": target.captureID, "table": target.table,
                "action": action, "via": "ax-focus", "effect": "unverifiable"
            ])
        }
        let available = live.actions(of: element)
        guard available.contains(action) else {
            throw HelperOpError.failed(
                "element \(target.index) does not support \(action)"
            )
        }
        do {
            guard try live.perform(action: action, on: element) else {
                throw HelperOpError.failed("action \(action) failed on element \(target.index)")
            }
        } catch AXLiveError.permission {
            throw HelperOpError.permission("accessibility permission is not granted")
        }
        return Reply.success(id: id, payload: [
            "app": app.name, "pid": Int(app.pid), "n": target.index,
            "capture_id": target.captureID, "table": target.table,
            "action": action, "via": action == "AXShowMenu" ? "ax-menu" : "ax-press",
            "effect": "unverifiable"
        ])
    }

    public struct ParsedIndex {
        public let captureID: String?
        public let token: String?
        public let index: Int?
    }

    public static func parseIndexFields(
        _ fields: [String: Any], requireTarget: Bool
    ) throws -> ParsedIndex {
        var captureID: String?
        if let rawCapture = fields["capture_id"] {
            guard let value = rawCapture as? String, !value.isEmpty else {
                throw HelperOpError.invalidArgs("capture_id must be a non-empty string")
            }
            captureID = value
        }
        var token: String?
        if let rawToken = fields["token"] {
            guard let value = rawToken as? String, !value.isEmpty else {
                throw HelperOpError.invalidArgs("token must be a non-empty string")
            }
            token = value
        }
        var index: Int?
        if let rawIndex = fields["index"] {
            if let value = JSONSupport.int(rawIndex) {
                guard value >= 1 else { throw HelperOpError.invalidArgs("index must be >= 1") }
                index = value
            } else if let string = rawIndex as? String, AXCaptureToken.parse(string) != nil {
                token = string
            } else {
                throw HelperOpError.invalidArgs("index must be a positive integer or token")
            }
        }
        if let rawTarget = fields["target"] {
            if let value = JSONSupport.int(rawTarget) {
                guard value >= 1 else {
                    throw HelperOpError.invalidArgs("target index must be >= 1")
                }
                if let existing = index, existing != value {
                    throw HelperOpError.invalidArgs("index and target disagree")
                }
                index = value
            } else if let string = rawTarget as? String, AXCaptureToken.parse(string) != nil {
                if let existing = token, existing != string {
                    throw HelperOpError.invalidArgs("token and target disagree")
                }
                token = string
            } else {
                throw HelperOpError.invalidArgs("target must be an element index or capture token")
            }
        }
        if requireTarget, index == nil, token == nil {
            throw HelperOpError.invalidArgs("element index or token is required")
        }
        return ParsedIndex(captureID: captureID, token: token, index: index)
    }

    static func parseWant(_ raw: Any?) throws -> (id: String?, text: String?) {
        guard let object = raw as? [String: Any] else {
            throw HelperOpError.invalidArgs("want must be an object with id or text")
        }
        var id: String?
        var text: String?
        if let rawID = object["id"] {
            guard let value = rawID as? String else {
                throw HelperOpError.invalidArgs("want.id must be a string")
            }
            id = value.isEmpty ? nil : value
        }
        if let rawText = object["text"] {
            guard let value = rawText as? String else {
                throw HelperOpError.invalidArgs("want.text must be a string")
            }
            text = value.isEmpty ? nil : value
        }
        guard id != nil || text != nil else {
            throw HelperOpError.invalidArgs("want requires id or text")
        }
        return (id, text)
    }

    static func mapError(_ error: Error) -> HelperOpError {
        if let op = error as? HelperOpError { return op }
        if let capture = error as? AXCaptureError {
            switch capture {
            case .stale(let message): return .stale(message)
            case .notFound(let message): return .notFound(message)
            }
        }
        if let liveError = error as? AXLiveError {
            switch liveError {
            case .permission: return .permission("accessibility permission is not granted")
            case .failed(let message): return .failed("accessibility action failed: \(message)")
            case .notFound(let message): return .notFound(message)
            }
        }
        return .failed("accessibility operation failed")
    }
}
