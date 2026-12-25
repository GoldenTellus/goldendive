import CoreGraphics
import Foundation

/// Strict JSON field readers. Booleans are never accepted as numbers; fractional
/// numbers are never accepted where an integer is required.
public enum JSONSupport {
    public static func isBool(_ value: Any?) -> Bool {
        guard let value else { return false }
        return CFGetTypeID(value as CFTypeRef) == CFBooleanGetTypeID()
    }

    public static func bool(_ value: Any?) -> Bool? {
        guard isBool(value) else { return nil }
        return (value as? NSNumber)?.boolValue
    }

    public static func string(_ value: Any?) -> String? {
        value as? String
    }

    public static func trimmedString(_ value: Any?) -> String? {
        guard let raw = value as? String else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    public static func int(_ value: Any?) -> Int? {
        guard let value, !isBool(value), let number = value as? NSNumber else { return nil }
        let type = String(cString: number.objCType)
        switch type {
        case "Q":
            let value = number.uint64Value
            return value <= UInt64(Int.max) ? Int(value) : nil
        case "i", "s", "l", "q", "I", "S", "L":
            let value = number.int64Value
            guard value >= Int64(Int.min), value <= Int64(Int.max) else { return nil }
            return Int(value)
        default:
            return nil
        }
    }

    public static func uint32(_ value: Any?) -> UInt32? {
        guard let value = int(value), value >= 0, value <= Int(UInt32.max) else { return nil }
        return UInt32(value)
    }

    public static func double(_ value: Any?) -> Double? {
        guard let value, !isBool(value), let number = value as? NSNumber else { return nil }
        let result = number.doubleValue
        return result.isFinite ? result : nil
    }

    public static func positiveDouble(_ value: Any?) -> Double? {
        guard let result = double(value), result > 0 else { return nil }
        return result
    }

    /// `[x, y]` or `{"x": .., "y": ..}`.
    public static func point(_ value: Any?) -> CGPoint? {
        if let array = value as? [Any], array.count == 2,
           let x = double(array[0]), let y = double(array[1]) {
            return CGPoint(x: x, y: y)
        }
        if let object = value as? [String: Any],
           let x = double(object["x"]), let y = double(object["y"]) {
            return CGPoint(x: x, y: y)
        }
        return nil
    }

    /// `[width, height]` or `{"width": .., "height": ..}`.
    public static func size(_ value: Any?) -> CGSize? {
        if let array = value as? [Any], array.count == 2,
           let width = double(array[0]), let height = double(array[1]) {
            return CGSize(width: width, height: height)
        }
        if let object = value as? [String: Any],
           let width = double(object["width"]), let height = double(object["height"]) {
            return CGSize(width: width, height: height)
        }
        return nil
    }

    /// `{"x","y","width","height"}`, `[x, y, width, height]` or a "x,y,w,h" string.
    public static func rect(_ value: Any?) -> CGRect? {
        if let object = value as? [String: Any],
           let x = double(object["x"]), let y = double(object["y"]),
           let width = double(object["width"]), let height = double(object["height"]),
           width > 0, height > 0 {
            return CGRect(x: x, y: y, width: width, height: height)
        }
        if let array = value as? [Any], array.count == 4,
           let x = double(array[0]), let y = double(array[1]),
           let width = double(array[2]), let height = double(array[3]),
           width > 0, height > 0 {
            return CGRect(x: x, y: y, width: width, height: height)
        }
        if let string = value as? String {
            let parts = string.split(separator: ",").map {
                $0.trimmingCharacters(in: .whitespaces)
            }
            guard parts.count == 4,
                  let x = Double(parts[0]), let y = Double(parts[1]),
                  let width = Double(parts[2]), let height = Double(parts[3]),
                  x.isFinite, y.isFinite, width > 0, height > 0 else { return nil }
            return CGRect(x: x, y: y, width: width, height: height)
        }
        return nil
    }

    public static func stringArray(_ value: Any?) -> [String]? {
        guard let array = value as? [Any] else { return nil }
        var out: [String] = []
        for item in array {
            guard let string = item as? String else { return nil }
            out.append(string)
        }
        return out
    }
}

/// Bounds and sanitizes untrusted text echoed in protocol errors.
public enum HelperText {
    public static func sanitize(_ raw: String, limit: Int = 120) -> String {
        guard limit > 0 else { return "" }
        var out = ""
        for character in raw {
            if out.count >= limit { return out + "..." }
            if character.isNewline || character == "\t" {
                out.append(" ")
            } else if let scalar = character.unicodeScalars.first,
                      scalar.value < 0x20 || scalar.value == 0x7F {
                out.append("?")
            } else {
                out.append(character)
            }
        }
        return out
    }
}

/// FNV-1a 32-bit hash rendered as lowercase hex (same convention as the
/// OpenSkydive upstream frame hash).
public enum FNV1a {
    public static func hash(_ data: Data) -> UInt32 {
        var hash: UInt32 = 0x811c9dc5
        data.withUnsafeBytes { raw in
            for byte in raw {
                hash ^= UInt32(byte)
                hash = hash &* 0x01000193
            }
        }
        return hash
    }

    public static func hex(_ data: Data) -> String {
        String(hash(data), radix: 16)
    }
}
