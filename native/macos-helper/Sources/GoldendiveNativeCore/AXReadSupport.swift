import ApplicationServices
import Foundation

struct RawProperties {
    var title = ""
    var description = ""
    var placeholder = ""
    var help = ""
    var enabled: Bool?
    var frame: AXFrame?
}

struct SecurityGate {
    let role: String
    let subrole: String
    let identifier: String
}

/// Element identity using the backend's hash/equality (CFHash+CFEqual live).
struct ElementIdentitySet {
    let backend: AXReadingBackend
    private var buckets: [Int: [AnyObject]] = [:]

    init(backend: AXReadingBackend) {
        self.backend = backend
    }

    mutating func insert(_ element: AnyObject) -> Bool {
        let key = backend.hash(element)
        if let existing = buckets[key],
           existing.contains(where: { backend.isEqual($0, element) }) {
            return false
        }
        buckets[key, default: []].append(element)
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
