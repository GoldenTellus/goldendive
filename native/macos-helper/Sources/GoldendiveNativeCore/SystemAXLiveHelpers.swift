import ApplicationServices
import CoreGraphics
import Foundation

extension SystemAXLiveBackend {
    func appElement(_ pid: pid_t) -> AnyObject {
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, timeout)
        return app as AnyObject
    }

    func mainWindow(_ app: AnyObject) -> AnyObject? {
        if let main = attribute(app, kAXMainWindowAttribute),
           CFGetTypeID(main as CFTypeRef) == AXUIElementGetTypeID() {
            return main as AnyObject
        }
        if let focused = attribute(app, kAXFocusedWindowAttribute),
           CFGetTypeID(focused as CFTypeRef) == AXUIElementGetTypeID() {
            return focused as AnyObject
        }
        if let windows = attribute(app, kAXWindowsAttribute) as? [AnyObject],
           let first = windows.first(where: { CFGetTypeID($0 as CFTypeRef) == AXUIElementGetTypeID() }) {
            return first
        }
        return nil
    }

    func children(of element: AnyObject) -> [AnyObject] {
        guard let raw = attribute(element, kAXChildrenAttribute) as? [AnyObject] else { return [] }
        return raw.filter { CFGetTypeID($0 as CFTypeRef) == AXUIElementGetTypeID() }
    }

    func attribute(_ element: AnyObject, _ name: String) -> AnyObject? {
        var ref: CFTypeRef?
        guard AXUIElementCopyAttributeValue(
            element as! AXUIElement, name as CFString, &ref
        ) == .success else { return nil }
        return ref
    }

    /// Fail-closed gate: reads role/subrole/identifier only. Any error other than
    /// attributeUnsupported/noValue drops the node (nil).
    func gateString(_ element: AnyObject, _ name: String, required: Bool) -> String? {
        var ref: CFTypeRef?
        let error = AXUIElementCopyAttributeValue(
            element as! AXUIElement, name as CFString, &ref
        )
        switch error {
        case .success:
            guard let string = ref as? String else { return required ? nil : "" }
            if required, string.isEmpty { return nil }
            return string
        case .attributeUnsupported, .noValue:
            return required ? nil : ""
        default:
            return nil
        }
    }

    func describe(
        _ element: AnyObject, role: String, subrole: String, identifier: String, inMenuBar: Bool
    ) -> AXLiveElement {
        let limit = maxTextLength
        let names = [
            kAXTitleAttribute, kAXDescriptionAttribute, "AXPlaceholderValue",
            kAXHelpAttribute, kAXEnabledAttribute, kAXPositionAttribute, kAXSizeAttribute
        ]
        var ref: CFArray?
        var values: [AnyObject] = []
        if AXUIElementCopyMultipleAttributeValues(
            element as! AXUIElement, names as CFArray, [], &ref
        ) == .success, let raw = ref as? [AnyObject] {
            values = raw
        }
        func string(_ index: Int) -> String {
            guard index < values.count, let value = values[index] as? String else { return "" }
            return AXText.clean(value, limit: limit)
        }
        func bool(_ index: Int) -> Bool? {
            guard index < values.count else { return nil }
            if let value = values[index] as? Bool { return value }
            return (values[index] as? NSNumber)?.boolValue
        }
        let position = values.count > 5 ? values[5] : nil
        let size = values.count > 6 ? values[6] : nil
        let frame = frameValue(position: position, size: size)
        return AXLiveElement(
            handle: element,
            role: AXText.clean(role, limit: limit),
            subrole: AXText.clean(subrole, limit: limit),
            identifier: AXText.clean(identifier, limit: limit),
            title: string(0),
            label: string(1),
            placeholder: string(2),
            help: string(3),
            enabled: bool(4),
            frame: frame,
            actions: [],
            inMenuBar: inMenuBar
        )
    }
}
