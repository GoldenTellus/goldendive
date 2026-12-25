import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers
#if canImport(Vision)
import Vision
#endif

public protocol OCRRecognizing {
    func recognizeText(_ image: CGImage) throws -> [OCRLine]
}

public struct SystemOCRRecognizer: OCRRecognizing {
    public init() {}

    public func recognizeText(_ image: CGImage) throws -> [OCRLine] {
        #if canImport(Vision)
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.recognitionLanguages = ["zh-Hans", "zh-Hant", "en-US"]
        request.usesLanguageCorrection = true
        let handler = VNImageRequestHandler(cgImage: image, options: [:])
        do {
            try handler.perform([request])
        } catch {
            throw CaptureError.failed(
                "text recognition failed: \(error.localizedDescription)"
            )
        }
        let width = Double(image.width)
        let height = Double(image.height)
        return (request.results ?? []).compactMap { observation in
            guard let candidate = observation.topCandidates(1).first else { return nil }
            return OCRGeometry.convert(
                text: candidate.string,
                boundingBox: observation.boundingBox,
                confidence: Double(candidate.confidence),
                imageWidth: width,
                imageHeight: height
            )
        }
        #else
        throw CaptureError.failed("text recognition is unavailable on this platform")
        #endif
    }
}

/// Encodes an already-masked CGImage into the final RawCapture. Hash and OCR
/// are computed from the masked image bytes so secure pixels cannot leak.
public enum CaptureCodec {
    public static func encode(
        _ image: CGImage,
        options: CaptureRequestOptions,
        recognizer: OCRRecognizing = SystemOCRRecognizer()
    ) throws -> RawCapture {
        let data = try encodeImage(image, format: options.format, quality: options.quality)
        let ocr = options.ocr ? try recognizer.recognizeText(image) : nil
        return RawCapture(
            data: data, width: image.width, height: image.height,
            hash: FNV1a.hex(data), ocr: ocr
        )
    }

    public static func encodeImage(
        _ image: CGImage, format: CaptureFormat, quality: Double
    ) throws -> Data {
        let data = NSMutableData()
        let type: CFString = format == .png
            ? UTType.png.identifier as CFString
            : UTType.jpeg.identifier as CFString
        guard let destination = CGImageDestinationCreateWithData(data, type, 1, nil) else {
            throw CaptureError.failed("failed to create image encoder")
        }
        if format == .jpeg {
            let clamped = max(0.1, min(1.0, quality))
            let properties = [kCGImageDestinationLossyCompressionQuality: clamped] as CFDictionary
            CGImageDestinationAddImage(destination, image, properties)
        } else {
            CGImageDestinationAddImage(destination, image, nil)
        }
        guard CGImageDestinationFinalize(destination) else {
            throw CaptureError.failed("failed to finalize encoded image")
        }
        return data as Data
    }

    public static func scaleDownIfNeeded(_ image: CGImage, maxWidth: Int?) -> CGImage {
        guard let maxWidth, maxWidth > 0, image.width > maxWidth else { return image }
        let target = CaptureGeometry.scaledSize(
            native: CGSize(width: image.width, height: image.height), maxWidth: maxWidth
        )
        let width = max(1, Int(target.width))
        let height = max(1, Int(target.height))
        guard let context = CGContext(
            data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return image }
        context.interpolationQuality = .high
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        return context.makeImage() ?? image
    }
}

public enum OCRGeometry {
    /// Converts Vision's normalized bottom-left bounding box to top-left pixels.
    public static func convert(
        text: String, boundingBox: CGRect, confidence: Double,
        imageWidth: Double, imageHeight: Double
    ) -> OCRLine {
        OCRLine(
            text: text,
            x: Double(boundingBox.minX) * imageWidth,
            y: (1 - Double(boundingBox.maxY)) * imageHeight,
            width: Double(boundingBox.width) * imageWidth,
            height: Double(boundingBox.height) * imageHeight,
            confidence: confidence
        )
    }
}
