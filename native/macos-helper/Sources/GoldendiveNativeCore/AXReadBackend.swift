import ApplicationServices
import Foundation

/// Result of one read-only AX attribute query. `absent` covers a successful
/// read with no value plus `attributeUnsupported`/`noValue`; every other error
/// is `failure` (or `permission` for `apiDisabled`) so the walk can fail closed.
public enum AXAttributeRead {
    case value(AnyObject)
    case absent
    case permission
    case failure
}

/// Injectable read-only AX layer used by `SystemAXTreeReader` so security
/// ordering, error handling and bounds can be tested without TCC or live AX.
public protocol AXReadingBackend {
    func applicationElement(pid: pid_t) -> AnyObject
    func setMessagingTimeout(_ element: AnyObject, seconds: Float)
    func readAttribute(_ element: AnyObject, _ name: String) -> AXAttributeRead
    func readAttributes(_ element: AnyObject, _ names: [String]) -> [AXAttributeRead]
    func isElement(_ value: AnyObject) -> Bool
    func isEqual(_ lhs: AnyObject, _ rhs: AnyObject) -> Bool
    func hash(_ element: AnyObject) -> Int
}

/// Public ApplicationServices implementation of `AXReadingBackend`.
public struct SystemAXBackend: AXReadingBackend {
    public init() {}

    public func applicationElement(pid: pid_t) -> AnyObject {
        AXUIElementCreateApplication(pid)
    }

    public func setMessagingTimeout(_ element: AnyObject, seconds: Float) {
        _ = AXUIElementSetMessagingTimeout(element as! AXUIElement, seconds)
    }

    public func readAttribute(_ element: AnyObject, _ name: String) -> AXAttributeRead {
        var ref: CFTypeRef?
        let error = AXUIElementCopyAttributeValue(
            element as! AXUIElement, name as CFString, &ref
        )
        switch error {
        case .success:
            return SystemAXBackend.outcome(ref)
        case .attributeUnsupported, .noValue:
            return .absent
        case .apiDisabled:
            return .permission
        default:
            return .failure
        }
    }

    public func readAttributes(_ element: AnyObject, _ names: [String]) -> [AXAttributeRead] {
        var ref: CFArray?
        let error = AXUIElementCopyMultipleAttributeValues(
            element as! AXUIElement, names as CFArray, [], &ref
        )
        switch error {
        case .success:
            let values = (ref as? [AnyObject]) ?? []
            return names.indices.map { index in
                index < values.count ? SystemAXBackend.outcome(values[index]) : .failure
            }
        case .attributeUnsupported, .noValue:
            return names.map { _ in .absent }
        case .apiDisabled:
            return names.map { _ in .permission }
        default:
            return names.map { _ in .failure }
        }
    }

    public func isElement(_ value: AnyObject) -> Bool {
        CFGetTypeID(value) == AXUIElementGetTypeID()
    }

    public func isEqual(_ lhs: AnyObject, _ rhs: AnyObject) -> Bool {
        CFEqual(lhs as CFTypeRef, rhs as CFTypeRef)
    }

    public func hash(_ element: AnyObject) -> Int {
        Int(CFHash(element as CFTypeRef))
    }

    /// Attribute batch entries can be values, an AXError wrapped in AXValue,
    /// null, or absent. Only attributeUnsupported/noValue are "absent".
    private static func outcome(_ object: AnyObject?) -> AXAttributeRead {
        guard let object else { return .absent }
        if object is NSNull || CFGetTypeID(object) == CFNullGetTypeID() { return .absent }
        if CFGetTypeID(object) == AXValueGetTypeID() {
            var error = AXError.success
            if AXValueGetValue(object as! AXValue, .axError, &error) {
                return errorOutcome(error)
            }
        }
        return .value(object)
    }

    static func errorOutcome(_ error: AXError) -> AXAttributeRead {
        switch error {
        case .success, .attributeUnsupported, .noValue:
            return .absent
        case .apiDisabled:
            return .permission
        default:
            return .failure
        }
    }
}
