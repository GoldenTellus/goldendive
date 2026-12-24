import ApplicationServices
import Foundation

/// Tracks AX elements already visited using CFHash buckets plus CFEqual, avoiding cycles.
struct ElementIdentitySet {
    private var buckets: [CFHashCode: [AXUIElement]] = [:]

    mutating func insert(_ element: AXUIElement) -> Bool {
        let hash = CFHash(element)
        if let existing = buckets[hash], existing.contains(where: { CFEqual($0, element) }) {
            return false
        }
        buckets[hash, default: []].append(element)
        return true
    }
}

func stringValue(_ value: AnyObject?) -> String {
    guard let value, CFGetTypeID(value) != AXValueGetTypeID() else { return "" }
    return value as? String ?? ""
}

func boolValue(_ value: AnyObject?) -> Bool? {
    guard let value, CFGetTypeID(value) != AXValueGetTypeID() else { return nil }
    if let bool = value as? Bool { return bool }
    return (value as? NSNumber)?.boolValue
}

func frameValue(position: AnyObject?, size: AnyObject?) -> AXFrame? {
    guard let position, let size,
          CFGetTypeID(position) == AXValueGetTypeID(),
          CFGetTypeID(size) == AXValueGetTypeID() else { return nil }
    var point = CGPoint.zero
    var dimensions = CGSize.zero
    guard AXValueGetValue(position as! AXValue, .cgPoint, &point),
          AXValueGetValue(size as! AXValue, .cgSize, &dimensions) else { return nil }
    return AXFrame(
        x: Double(point.x), y: Double(point.y),
        width: Double(dimensions.width), height: Double(dimensions.height)
    )
}
