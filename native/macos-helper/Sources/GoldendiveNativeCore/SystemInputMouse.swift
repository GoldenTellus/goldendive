import AppKit
import Carbon
import CoreGraphics
import Foundation

extension SystemInputBackend {
    public func postMouseStep(_ step: PlannedMouseStep, context: InputExecutionContext) -> Bool {
        switch step {
        case .pause(let milliseconds):
            if milliseconds > 0 { usleep(useconds_t(milliseconds * 1000)) }
            return true
        case .move(let point):
            return postMouse(type: .mouseMoved, point: point, context: context, clickCount: 0, flagsRaw: 0)
        case .down(let point, let button, let clickCount, let flagsRaw):
            let type: CGEventType = button == .left ? .leftMouseDown
                : (button == .right ? .rightMouseDown : .otherMouseDown)
            return postMouse(type: type, point: point, context: context, clickCount: clickCount, flagsRaw: flagsRaw, button: button)
        case .up(let point, let button, let clickCount, let flagsRaw):
            let type: CGEventType = button == .left ? .leftMouseUp
                : (button == .right ? .rightMouseUp : .otherMouseUp)
            return postMouse(type: type, point: point, context: context, clickCount: clickCount, flagsRaw: flagsRaw, button: button)
        case .drag(let point, let delta, let flagsRaw):
            return postMouse(
                type: .leftMouseDragged, point: point, context: context,
                clickCount: 1, flagsRaw: flagsRaw, delta: delta
            )
        }
    }

    public func postKeys(_ strokes: [InputKeyStroke], context: InputExecutionContext) -> Bool {
        for stroke in strokes {
            if !postKeyStroke(stroke, down: true, context: context) { return false }
            usleep(8_000)
            if !postKeyStroke(stroke, down: false, context: context) { return false }
            usleep(8_000)
        }
        return true
    }

    public func postScroll(_ tick: ScrollTick, at point: CGPoint, context: InputExecutionContext) -> Bool {
        guard let event = CGEvent(
            scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2,
            wheel1: tick.dy, wheel2: tick.dx, wheel3: 0
        ) else { return false }
        event.location = point
        switch context.route {
        case .foreground:
            _ = CGWarpMouseCursorPosition(point)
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

    public func frontmostPID() -> pid_t? {
        NSWorkspace.shared.frontmostApplication?.processIdentifier
    }

    public func activate(pid: pid_t) -> Bool {
        guard let app = NSRunningApplication(processIdentifier: pid) else { return false }
        return app.activate(options: [])
    }

    public func windowSnapshot(pid: pid_t) -> FocusWindowSnapshot {
        var normal = Set<UInt32>()
        var panels = Set<UInt32>()
        guard let list = CGWindowListCopyWindowInfo([.excludeDesktopElements], kCGNullWindowID)
            as? [[String: Any]] else {
            return FocusWindowSnapshot(normalIDs: normal, panelIDs: panels)
        }
        for entry in list {
            guard let owner = entry[kCGWindowOwnerPID as String] as? pid_t, owner == pid,
                  let number = entry[kCGWindowNumber as String] as? UInt32,
                  let boundsDict = entry[kCGWindowBounds as String] as? [String: Any],
                  let rect = CGRect(dictionaryRepresentation: boundsDict as CFDictionary),
                  rect.width > 50, rect.height > 50 else { continue }
            let layer = (entry[kCGWindowLayer as String] as? Int) ?? 0
            let onscreen = (entry[kCGWindowIsOnscreen as String] as? Bool) ?? false
            if layer == 0 {
                normal.insert(number)
            } else if onscreen && rect.width > 180 && rect.height > 60 {
                panels.insert(number)
            }
        }
        return FocusWindowSnapshot(normalIDs: normal, panelIDs: panels)
    }

    public func secureEventInputEnabled() -> Bool {
        IsSecureEventInputEnabled()
    }

    public func pause(milliseconds: Int) {
        if milliseconds > 0 { usleep(useconds_t(milliseconds * 1000)) }
    }

    func nextEventNumber() -> Int {
        eventNumberLock.lock()
        defer { eventNumberLock.unlock() }
        eventCounter += 1
        return eventCounter
    }

    func postMouse(
        type: CGEventType, point: CGPoint, context: InputExecutionContext,
        clickCount: Int, flagsRaw: UInt64, button: MouseButtonKind = .left,
        delta: CGPoint? = nil
    ) -> Bool {
        let event: CGEvent?
        switch context.route {
        case .foreground:
            event = CGEvent(
                mouseEventSource: nil, mouseType: type,
                mouseCursorPosition: point, mouseButton: button.cgButton
            )
        case .background:
            if let pid = context.pid, let windowID = context.windowID,
               let frame = context.windowFrame {
                event = makeWindowMouseEvent(
                    type: type, point: point, windowFrame: frame,
                    windowID: windowID, pid: pid, clickCount: clickCount, flagsRaw: flagsRaw
                )
            } else if let pid = context.pid {
                let cg = CGEvent(
                    mouseEventSource: nil, mouseType: type,
                    mouseCursorPosition: point, mouseButton: button.cgButton
                )
                cg?.setIntegerValueField(.eventTargetUnixProcessID, value: Int64(pid))
                event = cg
            } else {
                event = CGEvent(
                    mouseEventSource: nil, mouseType: type,
                    mouseCursorPosition: point, mouseButton: button.cgButton
                )
            }
        }
        guard let event else { return false }
        event.flags = CGEventFlags(rawValue: flagsRaw)
        if clickCount > 0 {
            event.setIntegerValueField(.mouseEventClickState, value: Int64(clickCount))
        }
        if let delta {
            event.setIntegerValueField(.mouseEventDeltaX, value: Int64(delta.x.rounded()))
            event.setIntegerValueField(.mouseEventDeltaY, value: Int64(delta.y.rounded()))
        }
        if context.route == .background, let pid = context.pid {
            event.postToPid(pid)
        } else {
            event.post(tap: .cghidEventTap)
        }
        return true
    }

    func makeWindowMouseEvent(
        type: CGEventType, point: CGPoint, windowFrame: CGRect,
        windowID: UInt32, pid: pid_t, clickCount: Int, flagsRaw: UInt64
    ) -> CGEvent? {
        let nsType = SystemInputBackend.nsEventType(for: type)
        let local = CGPoint(x: point.x - windowFrame.minX, y: point.y - windowFrame.minY)
        let screenHeight = Double(CGDisplayBounds(CGMainDisplayID()).height)
        let nsLocation = CGPoint(x: local.x, y: (screenHeight > 0 ? screenHeight : 1440) - local.y)
        let nsFlags = SystemInputBackend.nsFlags(flagsRaw)
        guard let ns = NSEvent.mouseEvent(
            with: nsType, location: nsLocation, modifierFlags: nsFlags,
            timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: Int(windowID), context: nil,
            eventNumber: nextEventNumber(), clickCount: max(1, clickCount),
            pressure: (type == .leftMouseDown || type == .rightMouseDown || type == .otherMouseDown) ? 1 : 0
        ), let cg = ns.cgEvent else { return nil }
        cg.setIntegerValueField(.eventTargetUnixProcessID, value: Int64(pid))
        cg.setIntegerValueField(.mouseEventWindowUnderMousePointer, value: Int64(windowID))
        cg.setIntegerValueField(
            .mouseEventWindowUnderMousePointerThatCanHandleThisEvent, value: Int64(windowID)
        )
        cg.flags = CGEventFlags(rawValue: flagsRaw)
        cg.setIntegerValueField(.mouseEventClickState, value: Int64(max(1, clickCount)))
        return cg
    }

    static func nsEventType(for type: CGEventType) -> NSEvent.EventType {
        switch type {
        case .mouseMoved: return .mouseMoved
        case .leftMouseDown: return .leftMouseDown
        case .leftMouseUp: return .leftMouseUp
        case .leftMouseDragged: return .leftMouseDragged
        case .rightMouseDown: return .rightMouseDown
        case .rightMouseUp: return .rightMouseUp
        case .otherMouseDown: return .otherMouseDown
        case .otherMouseUp: return .otherMouseUp
        default: return .mouseMoved
        }
    }

    static func nsFlags(_ raw: UInt64) -> NSEvent.ModifierFlags {
        let flags = CGEventFlags(rawValue: raw)
        var out: NSEvent.ModifierFlags = []
        if flags.contains(.maskCommand) { out.insert(.command) }
        if flags.contains(.maskControl) { out.insert(.control) }
        if flags.contains(.maskAlternate) { out.insert(.option) }
        if flags.contains(.maskShift) { out.insert(.shift) }
        if flags.contains(.maskSecondaryFn) { out.insert(.function) }
        return out
}
}
