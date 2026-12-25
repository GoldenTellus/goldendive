import CoreGraphics
import Foundation

public enum MouseButtonKind: String, Equatable, Sendable {
    case left, right, middle

    public var cgButton: CGMouseButton {
        switch self {
        case .left: return .left
        case .right: return .right
        case .middle: return .center
        }
    }

    public static func parse(_ raw: String?) -> MouseButtonKind? {
        switch (raw ?? "left").lowercased() {
        case "left", "l": return .left
        case "right", "r": return .right
        case "middle", "other", "center", "m": return .middle
        default: return nil
        }
    }
}

public enum PlannedMouseStep: Equatable, Sendable {
    case move(CGPoint)
    case down(point: CGPoint, button: MouseButtonKind, clickCount: Int, flagsRaw: UInt64)
    case up(point: CGPoint, button: MouseButtonKind, clickCount: Int, flagsRaw: UInt64)
    case drag(point: CGPoint, delta: CGPoint, flagsRaw: UInt64)
    case pause(milliseconds: Int)
}

public enum MousePlan {
    public static let maxHoldMs = 5000
    public static let defaultHoldMs = 22
    public static let dragSteps = 14
    public static let dragStepDelayMs = 12

    public static func click(
        at point: CGPoint,
        button: MouseButtonKind,
        count: Int,
        holdMs: Int,
        flagsRaw: UInt64
    ) -> [PlannedMouseStep] {
        let clicks = max(1, count)
        let hold = min(max(0, holdMs), maxHoldMs)
        var steps: [PlannedMouseStep] = [.move(point), .pause(milliseconds: 8)]
        for index in 1...clicks {
            steps.append(.down(point: point, button: button, clickCount: index, flagsRaw: flagsRaw))
            steps.append(.pause(milliseconds: hold))
            steps.append(.up(point: point, button: button, clickCount: index, flagsRaw: flagsRaw))
            if index < clicks { steps.append(.pause(milliseconds: 40)) }
        }
        return steps
    }

    public static func drag(
        from: CGPoint,
        to: CGPoint,
        steps: Int = dragSteps,
        flagsRaw: UInt64 = 0
    ) -> [PlannedMouseStep] {
        let count = max(2, min(steps, 64))
        var plan: [PlannedMouseStep] = [
            .move(from),
            .pause(milliseconds: 8),
            .down(point: from, button: .left, clickCount: 1, flagsRaw: flagsRaw),
            .pause(milliseconds: 25)
        ]
        var previous = from
        for index in 1...count {
            let t = Double(index) / Double(count)
            let point = CGPoint(
                x: from.x + (to.x - from.x) * t,
                y: from.y + (to.y - from.y) * t
            )
            let delta = CGPoint(x: point.x - previous.x, y: point.y - previous.y)
            plan.append(.drag(point: point, delta: delta, flagsRaw: flagsRaw))
            plan.append(.pause(milliseconds: dragStepDelayMs))
            previous = point
        }
        plan.append(.up(point: to, button: .left, clickCount: 1, flagsRaw: flagsRaw))
        return plan
    }
}

public struct ScrollTick: Equatable, Sendable {
    public let dx: Int32
    public let dy: Int32
}

public enum ScrollPlan {
    public static let pixelsPerPage: Double = 360.0
    public static let maxTickPixels: Double = 60.0
    public static let tickDelayMs = 14

    public static func normDirection(_ raw: String?) -> String? {
        switch (raw ?? "down").lowercased() {
        case "up", "down", "left", "right": return (raw ?? "down").lowercased()
        default: return nil
        }
    }

    public static func ticks(direction: String, pages: Double) -> [ScrollTick] {
        let clampedPages = max(0.1, min(10.0, pages))
        let total = Int((clampedPages * pixelsPerPage).rounded())
        let steps = max(1, Int((Double(total) / maxTickPixels).rounded(.up)))
        let dir = direction.lowercased()
        let sign: Int32 = (dir == "up" || dir == "left") ? 1 : -1
        let horizontal = (dir == "left" || dir == "right")
        var out: [ScrollTick] = []
        out.reserveCapacity(steps)
        var remaining = total
        for index in 0..<steps {
            let left = steps - index
            let magnitude = Int32((remaining + left - 1) / left)
            remaining -= Int(magnitude)
            let signed = sign * magnitude
            out.append(horizontal ? ScrollTick(dx: signed, dy: 0) : ScrollTick(dx: 0, dy: signed))
        }
        return out
    }
}

public struct TextStroke: Equatable, Sendable {
    public let keyCode: UInt16
    public let flagsRaw: UInt64
    public let unicode: [UInt16]
}

public enum TextPlan {
    /// Splits Unicode text into key events. `\n` -> Return, `\t` -> Tab,
    /// printable ASCII carries its ANSI keycode, everything else (CJK, emoji)
    /// carries a UTF-16 payload with keycode 0 for `CGEvent.keyboardSetUnicodeString`.
    public static func strokes(for text: String) -> [TextStroke] {
        var out: [TextStroke] = []
        for character in text {
            if character == "\n" || character == "\r" {
                out.append(TextStroke(keyCode: 36, flagsRaw: 0, unicode: Array("\r".utf16)))
            } else if character == "\t" {
                out.append(TextStroke(keyCode: 48, flagsRaw: 0, unicode: Array("\t".utf16)))
            } else {
                let string = String(character)
                let utf16 = Array(string.utf16)
                if character.isASCII, let (code, needsShift) = KeyMapping.keyCode(for: string) {
                    let flags = needsShift ? CGEventFlags.maskShift.rawValue : 0
                    out.append(TextStroke(keyCode: code, flagsRaw: flags, unicode: utf16))
                } else {
                    out.append(TextStroke(keyCode: 0, flagsRaw: 0, unicode: utf16))
                }
            }
        }
        return out
    }
}
