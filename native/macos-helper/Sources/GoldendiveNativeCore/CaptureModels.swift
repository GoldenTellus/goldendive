import CoreGraphics
import Foundation

public enum CaptureFormat: String, Equatable, Sendable {
    case png, jpeg

    public var mime: String {
        self == .png ? "image/png" : "image/jpeg"
    }

    public var base64Key: String { rawValue }

    public static func parse(_ raw: Any?) throws -> CaptureFormat {
        guard let raw else { return .png }
        guard let string = raw as? String else {
            throw HelperOpError.invalidArgs("format must be png or jpeg")
        }
        switch string.lowercased() {
        case "png": return .png
        case "jpeg", "jpg": return .jpeg
        default:
            throw HelperOpError.invalidArgs("format must be png or jpeg")
        }
    }
}

public struct CaptureRequestOptions: Equatable, Sendable {
    public let maxWidth: Int?
    public let format: CaptureFormat
    public let quality: Double
    public let ocr: Bool

    public init(
        maxWidth: Int? = nil, format: CaptureFormat = .png,
        quality: Double = 0.75, ocr: Bool = false
    ) {
        self.maxWidth = maxWidth
        self.format = format
        self.quality = quality
        self.ocr = ocr
    }

    public static func parse(_ fields: [String: Any]) throws -> CaptureRequestOptions {
        var maxWidth: Int?
        if let raw = fields["max_width"], raw is NSNull == false {
            guard let value = JSONSupport.int(raw), value >= 1, value <= 8192 else {
                throw HelperOpError.invalidArgs("max_width must be an integer between 1 and 8192")
            }
            maxWidth = value
        }
        let format = try CaptureFormat.parse(fields["format"])
        var quality = 0.75
        if let raw = fields["quality"], raw is NSNull == false {
            guard let value = JSONSupport.double(raw), value > 0, value <= 1 else {
                throw HelperOpError.invalidArgs("quality must be a number between 0 and 1")
            }
            quality = value
        }
        var ocr = false
        if let raw = fields["ocr"], raw is NSNull == false {
            guard let value = JSONSupport.bool(raw) else {
                throw HelperOpError.invalidArgs("ocr must be a boolean")
            }
            ocr = value
        }
        return CaptureRequestOptions(
            maxWidth: maxWidth, format: format, quality: quality, ocr: ocr
        )
    }
}

public struct OCRLine: Equatable, Sendable {
    public let text: String
    public let x: Double
    public let y: Double
    public let width: Double
    public let height: Double
    public let confidence: Double

    public func jsonObject() -> [String: Any] {
        [
            "text": text, "x": x, "y": y, "width": width, "height": height,
            "confidence": confidence
        ]
    }
}

public struct RawCapture: Sendable {
    public let data: Data
    public let width: Int
    public let height: Int
    public let hash: String
    public let ocr: [OCRLine]?

    public init(data: Data, width: Int, height: Int, hash: String, ocr: [OCRLine]? = nil) {
        self.data = data
        self.width = width
        self.height = height
        self.hash = hash
        self.ocr = ocr
    }
}

public enum CaptureError: Error, Equatable, Sendable {
    case permission
    case notFound(String)
    case invalidArgs(String)
    case failed(String)
    case timeout(String)

    public func helperError() -> HelperOpError {
        switch self {
        case .permission:
            return .permission("screen recording permission is not granted")
        case .notFound(let message): return .notFound(message)
        case .invalidArgs(let message): return .invalidArgs(message)
        case .failed(let message): return .failed(message)
        case .timeout(let message): return .timeout(message)
        }
    }
}

public enum CaptureEncoding {
    public static func writeFile(data: Data, path: String) throws {
        guard path.hasPrefix("/"), !path.contains("/../") else {
            throw HelperOpError.invalidArgs("path must be an absolute path without '..'")
        }
        let url = URL(fileURLWithPath: path)
        let parent = url.deletingLastPathComponent()
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: parent.path, isDirectory: &isDir),
              isDir.boolValue else {
            throw HelperOpError.failed("screenshot parent directory does not exist")
        }
        var st = stat()
        if lstat(path, &st) == 0 {
            if (st.st_mode & S_IFMT) == S_IFLNK {
                throw HelperOpError.denied("refusing to overwrite a symlink at path")
            }
            if (st.st_mode & S_IFMT) == S_IFDIR {
                throw HelperOpError.failed("path is a directory")
            }
        }
        do {
            try data.write(to: url, options: .atomic)
        } catch {
            throw HelperOpError.failed(
                "failed to write screenshot: \(HelperText.sanitize(error.localizedDescription, limit: 120))"
            )
        }
    }

    public static func payload(
        capture: RawCapture, options: CaptureRequestOptions, path: String?
    ) throws -> [String: Any] {
        if let path {
            try writeFile(data: capture.data, path: path)
        }
        var out: [String: Any] = [
            "format": options.format.rawValue,
            "mime": options.format.mime,
            "width": capture.width,
            "height": capture.height,
            "bytes": capture.data.count,
            "hash": capture.hash
        ]
        if let path {
            out["path"] = path
        } else {
            out[options.format.base64Key] = capture.data.base64EncodedString()
        }
        if let ocr = capture.ocr {
            out["text"] = ocr.map { $0.jsonObject() }
        }
        return out
    }

    public static func parsePath(_ fields: [String: Any]) throws -> String? {
        guard let raw = fields["path"] ?? fields["output"] else { return nil }
        guard let value = raw as? String, !value.isEmpty else {
            throw HelperOpError.invalidArgs("path must be a non-empty string")
        }
        return value
    }
}
