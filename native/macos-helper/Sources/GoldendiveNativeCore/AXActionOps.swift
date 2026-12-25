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
    let authCards: AXAuthCardRegistry

    public init(
        apps: RunningApps, captures: AXCaptureStore, live: AXLiveBackend,
        authCards: AXAuthCardRegistry = AXAuthCardRegistry()
    ) {
        self.apps = apps
        self.captures = captures
        self.live = live
        self.authCards = authCards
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
            var authCardID: String?
            if let rawCard = fields["auth_card_id"], !(rawCard is NSNull) {
                guard let card = rawCard as? String, !card.isEmpty else {
                    throw HelperOpError.invalidArgs("auth_card_id must be a non-empty string")
                }
                authCardID = card
            }
            guard let rawAction = fields["action"] ?? fields["name"] ?? fields["act"] else {
                return try performAct(
                    id: id, app: app, target: target, action: "AXPress",
                    authCardID: authCardID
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
            return try performAct(
                id: id, app: app, target: target, action: action,
                authCardID: authCardID
            )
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
        id: UInt64, app: AppInfo, target: AXResolvedTarget, action: String,
        authCardID: String? = nil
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
        if let intent = AXDangerousIntentDetector.detect(
            title: element.title, label: element.label, role: element.role
        ) {
            let targetToken = "\(target.captureID):\(target.index)"
            _ = try authCards.consume(
                cardID: authCardID, intent: intent, target: targetToken
            )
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
