import Foundation

/// Fail-closed secure-field detection. Role, subrole and identifier are checked;
/// any match skips the whole element and its subtree.
public enum AXSecurity {
    public static func isSecure(role: String, subrole: String = "", identifier: String = "") -> Bool {
        for raw in [role, subrole, identifier] {
            let lower = raw.lowercased()
            if lower.contains("secure") || lower.contains("password") || lower.contains("passcode") {
                return true
            }
        }
        return false
    }
}

public enum AXRole {
    public static func humanize(_ raw: String) -> String {
        let stripped = raw.hasPrefix("AX") ? String(raw.dropFirst(2)) : raw
        var out = ""
        for character in stripped {
            if character.isUppercase && !out.isEmpty && out.last != " " { out.append(" ") }
            out.append(character.lowercased())
        }
        return out.isEmpty ? "element" : out
    }

    public static func isWindow(_ raw: String) -> Bool {
        raw == "AXWindow"
    }

    public static func isDialog(_ raw: String) -> Bool {
        raw == "AXSheet" || raw == "AXDialog" || raw == "AXAlert"
    }

    public static func isEditable(_ raw: String, subrole: String = "") -> Bool {
        let roles: Set<String> = ["AXTextField", "AXTextArea", "AXComboBox", "AXSearchField"]
        let subroles: Set<String> = ["AXSearchField", "AXTextArea"]
        return roles.contains(raw) || subroles.contains(subrole)
    }

    public static func layer(for raw: String) -> String? {
        switch raw {
        case "AXMenu", "AXMenuBar": return "menu"
        case "AXPopover": return "popover"
        case "AXSheet": return "sheet"
        case "AXDialog", "AXAlert": return "dialog"
        default: return nil
        }
    }
}

/// Single-line sanitization and length bound for every text field in the AX payload.
public enum AXText {
    public static func clean(_ raw: String, limit: Int) -> String {
        guard limit > 0 else { return "" }
        let normalized = raw.replacingOccurrences(of: "\r\n", with: " ")
        var scalars = String.UnicodeScalarView()
        for scalar in normalized.unicodeScalars {
            if scalar.value < 0x20 || scalar.value == 0x7F {
                if scalar == "\n" || scalar == "\r" || scalar == "\t" { scalars.append(" ") }
            } else {
                scalars.append(scalar)
            }
        }
        let singleLine = String(scalars).trimmingCharacters(in: .whitespacesAndNewlines)
        if singleLine.count > limit {
            return String(singleLine.prefix(limit)) + "…"
        }
        return singleLine
    }
}
