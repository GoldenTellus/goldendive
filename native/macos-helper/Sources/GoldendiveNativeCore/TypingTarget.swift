import Foundation

public enum TypingTargetSource: String, Equatable, Sendable {
    case clicked, focused, only, clickedFocus = "clicked_focus"
}

/// Pure target-selection rules shared by `typetarget` and `type`. The helper
/// never guesses among several fields and never treats a secure field as a
/// typing target.
public enum TypingTarget {
    public static let maxClickDepth = 4
    public static let neverClickedFocus: Set<String> = [
        "AXWindow", "AXApplication", "AXSplitGroup", "AXWebArea", "AXSheet"
    ]

    public static func pick(
        clicked: Bool, focused: Bool, fields: Int, clickedFocus: Bool = false
    ) -> TypingTargetSource? {
        if clicked { return .clicked }
        if focused { return .focused }
        if clickedFocus { return .clickedFocus }
        return fields == 1 ? .only : nil
    }

    public static func ambiguous(
        clicked: Bool, focused: Bool, fields: Int, clickedFocus: Bool = false
    ) -> Bool {
        pick(clicked: clicked, focused: focused, fields: fields, clickedFocus: clickedFocus) == nil
            && fields > 1
    }

    public static func clickPutFocus(focusedRole: String, depth: Int) -> Bool {
        depth >= 0 && depth <= maxClickDepth && !focusedRole.isEmpty
            && !neverClickedFocus.contains(focusedRole)
    }

    public static func refusal(app: String, fields: Int, focusedRole: String) -> String {
        let on = focusedRole.isEmpty ? "on no element" : "on \(readable(focusedRole)), not a text field"
        return "nothing was typed: \(app)'s keyboard focus is \(on), and its window has \(fields) text fields, "
            + "so the text could land in the wrong one. Click the field you mean first, then type."
    }

    public static func secureRefusal(role: String = "") -> String {
        if role.isEmpty {
            return "refusing to type: keyboard focus is a secure input field"
        }
        return "refusing to type: keyboard focus is \(readable(role)) (secure input)"
    }

    static func readable(_ role: String) -> String {
        let bare = role.hasPrefix("AX") ? String(role.dropFirst(2)) : role
        return "a \(bare.lowercased())"
    }

    /// Number of trailing line breaks when the text also has non-break content.
    public static func trailingBreaks(_ text: String) -> Int? {
        let count = text.reversed().prefix { $0.isNewline }.count
        return count > 0 && count < text.count ? count : nil
    }
}

public enum AXRedaction {
    /// Secure fields never expose their label/title/value through any helper op.
    public static func safeLabel(_ label: String, secure: Bool) -> String {
        secure ? "" : label
    }

    public static func safeValue(_ value: String?, secure: Bool) -> String? {
        secure ? nil : value
    }
}

public struct TypingTargetFacts: Equatable, Sendable {
    public var foundTarget: Bool
    public var fields: Int
    public var focusedRole: String
    public var focusSecure: Bool
    public var targetSecure: Bool
    public var source: TypingTargetSource?
    public var refusal: String?
    public var role: String
    public var label: String
    public var multiline: Bool
    public var window: String
    public var appName: String

    public init(
        foundTarget: Bool, fields: Int, focusedRole: String, focusSecure: Bool = false,
        targetSecure: Bool = false, source: TypingTargetSource? = nil, refusal: String? = nil,
        role: String = "", label: String = "", multiline: Bool = false,
        window: String = "", appName: String = ""
    ) {
        self.foundTarget = foundTarget
        self.fields = fields
        self.focusedRole = focusedRole
        self.focusSecure = focusSecure
        self.targetSecure = targetSecure
        self.source = source
        self.refusal = refusal
        self.role = role
        self.label = label
        self.multiline = multiline
        self.window = window
        self.appName = appName
    }
}

public struct TypingTargetReport: Equatable, Sendable {
    public let found: Bool
    public let fields: Int
    public let focusedRole: String
    public let secure: Bool
    public let focusSecure: Bool
    public let source: TypingTargetSource?
    public let refusal: String?
    public let role: String?
    public let label: String?
    public let multiline: Bool?
    public let window: String

    public func jsonObject() -> [String: Any] {
        var out: [String: Any] = [
            "found": found,
            "fields": fields,
            "focused_role": focusedRole,
            "secure": secure,
            "focus_secure": focusSecure,
            "window": window
        ]
        if let source { out["source"] = source.rawValue }
        if let refusal { out["refusal"] = refusal }
        if let role, !role.isEmpty { out["role"] = role }
        if let label, !label.isEmpty { out["label"] = label }
        if let multiline { out["multiline"] = multiline }
        return out
    }
}

public enum TypingTargetReportBuilder {
    public static func build(_ facts: TypingTargetFacts) -> TypingTargetReport {
        let secure = facts.targetSecure || facts.focusSecure
        let refusal: String?
        if secure {
            refusal = facts.refusal ?? TypingTarget.secureRefusal(role: facts.focusedRole)
        } else if let explicit = facts.refusal {
            refusal = explicit
        } else if facts.source == nil, facts.fields > 1 {
            refusal = TypingTarget.refusal(
                app: facts.appName.isEmpty ? "the app" : facts.appName,
                fields: facts.fields,
                focusedRole: facts.focusedRole
            )
        } else {
            refusal = nil
        }
        let safeLabel = AXRedaction.safeLabel(facts.label, secure: secure)
        let found = facts.foundTarget && !secure
        return TypingTargetReport(
            found: found,
            fields: facts.fields,
            focusedRole: facts.focusedRole,
            secure: secure,
            focusSecure: facts.focusSecure,
            source: secure ? nil : facts.source,
            refusal: refusal,
            role: facts.role.isEmpty ? nil : facts.role,
            label: safeLabel.isEmpty ? nil : safeLabel,
            multiline: found ? facts.multiline : nil,
            window: facts.window
        )
    }
}
