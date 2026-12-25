import Carbon
import CoreGraphics
import Foundation

public enum KeySpecError: Error, Equatable {
    case empty
    case unknownModifier(String)
    case unknownKey(String)
}

public struct KeyChord: Equatable, Sendable {
    public let keyCode: UInt16
    public let flagsRaw: UInt64
    public let characters: String
    public let charactersIgnoringModifiers: String
    public let token: String

    public var flags: CGEventFlags { CGEventFlags(rawValue: flagsRaw) }
}

public enum KeyMapping {
    /// Parses xdotool-style specs (`Return`, `Escape`, `super+a`, `ctrl+shift+Tab`).
    public static func parse(_ spec: String) throws -> KeyChord {
        let parts = spec.split(separator: "+").map {
            String($0).trimmingCharacters(in: .whitespaces)
        }.filter { !$0.isEmpty }
        guard let token = parts.last else { throw KeySpecError.empty }
        var flags: CGEventFlags = []
        for modifier in parts.dropLast() {
            switch modifier.lowercased() {
            case "super", "cmd", "command", "meta": flags.insert(.maskCommand)
            case "ctrl", "control": flags.insert(.maskControl)
            case "alt", "opt", "option": flags.insert(.maskAlternate)
            case "shift": flags.insert(.maskShift)
            case "fn": flags.insert(.maskSecondaryFn)
            default: throw KeySpecError.unknownModifier(modifier)
            }
        }
        guard let (code, needsShift) = keyCode(for: token) else {
            throw KeySpecError.unknownKey(token)
        }
        if needsShift { flags.insert(.maskShift) }
        let chars = characters(for: token, flags: flags)
        return KeyChord(
            keyCode: code,
            flagsRaw: flags.rawValue,
            characters: chars,
            charactersIgnoringModifiers: chars,
            token: token
        )
    }

    public static func modifierFlags(_ names: [String]) -> CGEventFlags? {
        var flags: CGEventFlags = []
        for name in names {
            switch name.lowercased() {
            case "cmd", "command", "super", "meta": flags.insert(.maskCommand)
            case "ctrl", "control": flags.insert(.maskControl)
            case "alt", "opt", "option": flags.insert(.maskAlternate)
            case "shift": flags.insert(.maskShift)
            case "fn": flags.insert(.maskSecondaryFn)
            default: return nil
            }
        }
        return flags
    }

    public static func keyCode(for token: String) -> (CGKeyCode, Bool)? {
        if let named = namedKeys[token.lowercased()] { return (named, false) }
        if let symbol = keysymAliases[token.lowercased()], let mapped = asciiKeys[symbol] {
            return mapped
        }
        if token.count == 1, let character = token.first {
            if let mapped = asciiKeys[character] { return mapped }
            if character.isUppercase, let lower = character.lowercased().first,
               let mapped = asciiKeys[lower] {
                return (mapped.0, true)
            }
        }
        return nil
    }

    public static func characters(for token: String, flags: CGEventFlags) -> String {
        switch token.lowercased() {
        case "return", "enter", "kp_enter": return "\r"
        case "tab": return "\t"
        case "space": return " "
        case "escape", "esc": return "\u{1b}"
        case "backspace": return "\u{7f}"
        case "delete": return "\u{f728}"
        default: break
        }
        if let symbol = keysymAliases[token.lowercased()] { return String(symbol) }
        if token.count == 1, let character = token.first {
            if flags.contains(.maskShift) {
                return String(character).uppercased()
            }
            return String(character).lowercased()
        }
        return ""
    }

    public static let keysymAliases: [String: Character] = [
        "asterisk": "*", "exclam": "!", "at": "@", "numbersign": "#", "dollar": "$",
        "percent": "%", "asciicircum": "^", "ampersand": "&", "parenleft": "(",
        "parenright": ")", "underscore": "_", "colon": ":", "semicolon": ";",
        "question": "?", "backslash": "\\", "bracketleft": "[", "bracketright": "]",
        "braceleft": "{", "braceright": "}", "apostrophe": "'", "quotedbl": "\"",
        "grave": "`", "asciitilde": "~", "less": "<", "greater": ">", "bar": "|",
        "minus": "-", "equal": "=", "plus": "+", "comma": ",", "period": ".",
        "slash": "/", "space": " "
    ]

    private static let namedKeys: [String: CGKeyCode] = [
        "return": CGKeyCode(kVK_Return), "enter": CGKeyCode(kVK_Return),
        "kp_enter": CGKeyCode(kVK_ANSI_KeypadEnter),
        "kp_multiply": CGKeyCode(kVK_ANSI_KeypadMultiply),
        "kp_add": CGKeyCode(kVK_ANSI_KeypadPlus),
        "kp_subtract": CGKeyCode(kVK_ANSI_KeypadMinus),
        "kp_divide": CGKeyCode(kVK_ANSI_KeypadDivide),
        "kp_decimal": CGKeyCode(kVK_ANSI_KeypadDecimal),
        "kp_equal": CGKeyCode(kVK_ANSI_KeypadEquals),
        "tab": CGKeyCode(kVK_Tab), "space": CGKeyCode(kVK_Space),
        "backspace": CGKeyCode(kVK_Delete), "delete": CGKeyCode(kVK_ForwardDelete),
        "escape": CGKeyCode(kVK_Escape), "esc": CGKeyCode(kVK_Escape),
        "left": CGKeyCode(kVK_LeftArrow), "right": CGKeyCode(kVK_RightArrow),
        "up": CGKeyCode(kVK_UpArrow), "down": CGKeyCode(kVK_DownArrow),
        "home": CGKeyCode(kVK_Home), "end": CGKeyCode(kVK_End),
        "page_up": CGKeyCode(kVK_PageUp), "prior": CGKeyCode(kVK_PageUp),
        "page_down": CGKeyCode(kVK_PageDown), "next": CGKeyCode(kVK_PageDown),
        "f1": CGKeyCode(kVK_F1), "f2": CGKeyCode(kVK_F2), "f3": CGKeyCode(kVK_F3),
        "f4": CGKeyCode(kVK_F4), "f5": CGKeyCode(kVK_F5), "f6": CGKeyCode(kVK_F6),
        "f7": CGKeyCode(kVK_F7), "f8": CGKeyCode(kVK_F8), "f9": CGKeyCode(kVK_F9),
        "f10": CGKeyCode(kVK_F10), "f11": CGKeyCode(kVK_F11), "f12": CGKeyCode(kVK_F12),
        "f13": CGKeyCode(kVK_F13), "f14": CGKeyCode(kVK_F14), "f15": CGKeyCode(kVK_F15),
        "f16": CGKeyCode(kVK_F16), "f17": CGKeyCode(kVK_F17), "f18": CGKeyCode(kVK_F18),
        "f19": CGKeyCode(kVK_F19), "f20": CGKeyCode(kVK_F20),
        "plus": CGKeyCode(kVK_ANSI_KeypadPlus),
        "minus": CGKeyCode(kVK_ANSI_Minus), "equal": CGKeyCode(kVK_ANSI_Equal),
        "slash": CGKeyCode(kVK_ANSI_Slash), "period": CGKeyCode(kVK_ANSI_Period),
        "comma": CGKeyCode(kVK_ANSI_Comma), "bracketleft": CGKeyCode(kVK_ANSI_LeftBracket),
        "bracketright": CGKeyCode(kVK_ANSI_RightBracket),
        "backslash": CGKeyCode(kVK_ANSI_Backslash),
        "semicolon": CGKeyCode(kVK_ANSI_Semicolon),
        "apostrophe": CGKeyCode(kVK_ANSI_Quote), "grave": CGKeyCode(kVK_ANSI_Grave)
    ]

    private static let asciiKeys: [Character: (CGKeyCode, Bool)] = [
        "a": (CGKeyCode(kVK_ANSI_A), false), "b": (CGKeyCode(kVK_ANSI_B), false),
        "c": (CGKeyCode(kVK_ANSI_C), false), "d": (CGKeyCode(kVK_ANSI_D), false),
        "e": (CGKeyCode(kVK_ANSI_E), false), "f": (CGKeyCode(kVK_ANSI_F), false),
        "g": (CGKeyCode(kVK_ANSI_G), false), "h": (CGKeyCode(kVK_ANSI_H), false),
        "i": (CGKeyCode(kVK_ANSI_I), false), "j": (CGKeyCode(kVK_ANSI_J), false),
        "k": (CGKeyCode(kVK_ANSI_K), false), "l": (CGKeyCode(kVK_ANSI_L), false),
        "m": (CGKeyCode(kVK_ANSI_M), false), "n": (CGKeyCode(kVK_ANSI_N), false),
        "o": (CGKeyCode(kVK_ANSI_O), false), "p": (CGKeyCode(kVK_ANSI_P), false),
        "q": (CGKeyCode(kVK_ANSI_Q), false), "r": (CGKeyCode(kVK_ANSI_R), false),
        "s": (CGKeyCode(kVK_ANSI_S), false), "t": (CGKeyCode(kVK_ANSI_T), false),
        "u": (CGKeyCode(kVK_ANSI_U), false), "v": (CGKeyCode(kVK_ANSI_V), false),
        "w": (CGKeyCode(kVK_ANSI_W), false), "x": (CGKeyCode(kVK_ANSI_X), false),
        "y": (CGKeyCode(kVK_ANSI_Y), false), "z": (CGKeyCode(kVK_ANSI_Z), false),
        "0": (CGKeyCode(kVK_ANSI_0), false), "1": (CGKeyCode(kVK_ANSI_1), false),
        "2": (CGKeyCode(kVK_ANSI_2), false), "3": (CGKeyCode(kVK_ANSI_3), false),
        "4": (CGKeyCode(kVK_ANSI_4), false), "5": (CGKeyCode(kVK_ANSI_5), false),
        "6": (CGKeyCode(kVK_ANSI_6), false), "7": (CGKeyCode(kVK_ANSI_7), false),
        "8": (CGKeyCode(kVK_ANSI_8), false), "9": (CGKeyCode(kVK_ANSI_9), false),
        " ": (CGKeyCode(kVK_Space), false),
        "-": (CGKeyCode(kVK_ANSI_Minus), false), "_": (CGKeyCode(kVK_ANSI_Minus), true),
        "=": (CGKeyCode(kVK_ANSI_Equal), false), "+": (CGKeyCode(kVK_ANSI_Equal), true),
        "[": (CGKeyCode(kVK_ANSI_LeftBracket), false),
        "{": (CGKeyCode(kVK_ANSI_LeftBracket), true),
        "]": (CGKeyCode(kVK_ANSI_RightBracket), false),
        "}": (CGKeyCode(kVK_ANSI_RightBracket), true),
        "\\": (CGKeyCode(kVK_ANSI_Backslash), false),
        "|": (CGKeyCode(kVK_ANSI_Backslash), true),
        ";": (CGKeyCode(kVK_ANSI_Semicolon), false),
        ":": (CGKeyCode(kVK_ANSI_Semicolon), true),
        "'": (CGKeyCode(kVK_ANSI_Quote), false), "\"": (CGKeyCode(kVK_ANSI_Quote), true),
        ",": (CGKeyCode(kVK_ANSI_Comma), false), "<": (CGKeyCode(kVK_ANSI_Comma), true),
        ".": (CGKeyCode(kVK_ANSI_Period), false), ">": (CGKeyCode(kVK_ANSI_Period), true),
        "/": (CGKeyCode(kVK_ANSI_Slash), false), "?": (CGKeyCode(kVK_ANSI_Slash), true),
        "`": (CGKeyCode(kVK_ANSI_Grave), false), "~": (CGKeyCode(kVK_ANSI_Grave), true),
        "!": (CGKeyCode(kVK_ANSI_1), true), "@": (CGKeyCode(kVK_ANSI_2), true),
        "#": (CGKeyCode(kVK_ANSI_3), true), "$": (CGKeyCode(kVK_ANSI_4), true),
        "%": (CGKeyCode(kVK_ANSI_5), true), "^": (CGKeyCode(kVK_ANSI_6), true),
        "&": (CGKeyCode(kVK_ANSI_7), true), "*": (CGKeyCode(kVK_ANSI_8), true),
        "(": (CGKeyCode(kVK_ANSI_9), true), ")": (CGKeyCode(kVK_ANSI_0), true)
    ]
}
