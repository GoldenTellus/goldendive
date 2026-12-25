import AppKit
import Carbon
import CoreGraphics
import Foundation

public enum InputRoute: String, Equatable, Sendable {
    case background, foreground
}

public struct InputExecutionContext: Equatable, Sendable {
    public let pid: pid_t?
    public let windowID: UInt32?
    public let windowFrame: CGRect?
    public let route: InputRoute

    public init(pid: pid_t?, windowID: UInt32?, windowFrame: CGRect?, route: InputRoute) {
        self.pid = pid
        self.windowID = windowID
        self.windowFrame = windowFrame
        self.route = route
    }
}

public struct InputKeyStroke: Equatable, Sendable {
    public let keyCode: UInt16
    public let flagsRaw: UInt64
    public let unicode: [UInt16]
    public let characters: String

    public init(keyCode: UInt16, flagsRaw: UInt64, unicode: [UInt16], characters: String) {
        self.keyCode = keyCode
        self.flagsRaw = flagsRaw
        self.unicode = unicode
        self.characters = characters
    }
}

public struct FocusWindowSnapshot: Equatable, Sendable {
    public let normalIDs: Set<UInt32>
    public let panelIDs: Set<UInt32>

    public static func openedNewWindow(
        before: FocusWindowSnapshot, after: FocusWindowSnapshot
    ) -> Bool {
        !after.normalIDs.subtracting(before.normalIDs).isEmpty
            || !after.panelIDs.subtracting(before.panelIDs).isEmpty
    }
}

public protocol InputBackend {
    func postMouseStep(_ step: PlannedMouseStep, context: InputExecutionContext) -> Bool
    func postKeys(_ strokes: [InputKeyStroke], context: InputExecutionContext) -> Bool
    func postScroll(_ tick: ScrollTick, at point: CGPoint, context: InputExecutionContext) -> Bool
    func frontmostPID() -> pid_t?
    func activate(pid: pid_t) -> Bool
    func windowSnapshot(pid: pid_t) -> FocusWindowSnapshot
    func secureEventInputEnabled() -> Bool
    func pause(milliseconds: Int)
}

public final class SystemInputBackend: InputBackend {
    let eventNumberLock = NSLock()
    var eventCounter: Int = 1000

    public init() {}

    func postKeyStroke(
        _ stroke: InputKeyStroke, down: Bool, context: InputExecutionContext
    ) -> Bool {
        let flags = CGEventFlags(rawValue: stroke.flagsRaw)
        var event: CGEvent?
        if context.route == .background, let windowID = context.windowID, windowID != 0 {
            let nsFlags = SystemInputBackend.nsFlags(stroke.flagsRaw)
            let nsType: NSEvent.EventType = down ? .keyDown : .keyUp
            if let ns = NSEvent.keyEvent(
                with: nsType, location: .zero, modifierFlags: nsFlags,
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: Int(windowID),
                context: nil, characters: stroke.characters,
                charactersIgnoringModifiers: stroke.characters,
                isARepeat: false, keyCode: CGKeyCode(stroke.keyCode)
            ), let cg = ns.cgEvent {
                event = cg
            }
        }
        if event == nil {
            event = CGEvent(
                keyboardEventSource: nil, virtualKey: CGKeyCode(stroke.keyCode), keyDown: down
            )
        }
        guard let event else { return false }
        event.flags = flags
        if !stroke.unicode.isEmpty {
            stroke.unicode.withUnsafeBufferPointer { buffer in
                event.keyboardSetUnicodeString(
                    stringLength: buffer.count, unicodeString: buffer.baseAddress
                )
            }
        }
        switch context.route {
        case .foreground:
            event.post(tap: .cghidEventTap)
        case .background:
            if let pid = context.pid {
                event.postToPid(pid)
            } else {
                event.post(tap: .cghidEventTap)
            }
        }
        return true
    }

}
