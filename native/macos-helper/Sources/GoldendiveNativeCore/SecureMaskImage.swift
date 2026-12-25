import CoreGraphics
import Foundation

/// Applies black fills to an immutable CGImage using top-left pixel rects.
/// Masking happens before CaptureCodec computes bytes/hash/OCR.
public enum SecureMaskImage {
    public static func blackFill(
        _ image: CGImage, pixelRects: [CGRect]
    ) throws -> CGImage {
        guard !pixelRects.isEmpty else { return image }
        guard let context = CGContext(
            data: nil, width: image.width, height: image.height,
            bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            throw CaptureError.failed("failed to create secure mask context")
        }
        context.draw(
            image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height)
        )
        context.saveGState()
        // CGContext user space is bottom-left; flip so rects are top-left pixels.
        context.translateBy(x: 0, y: CGFloat(image.height))
        context.scaleBy(x: 1, y: -1)
        context.setFillColor(CGColor(red: 0, green: 0, blue: 0, alpha: 1))
        for rect in pixelRects {
            context.fill(rect.intersection(
                CGRect(x: 0, y: 0, width: image.width, height: image.height)
            ))
        }
        context.restoreGState()
        guard let masked = context.makeImage() else {
            throw CaptureError.failed("failed to finalize secure mask image")
        }
        return masked
    }
}
