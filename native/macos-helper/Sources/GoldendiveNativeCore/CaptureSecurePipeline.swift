import CoreGraphics
import Foundation

/// Masking pipeline shared by every op that emits frame bytes, a hash or OCR.
/// The probe runs before capture so a withheld frame never touches the
/// backend; masking runs on the CGImage before `CaptureCodec` encodes/hashes/OCRs.
extension CaptureService {
    func captureWindowMasked(
        windowID: UInt32, frame: CGRect, backingScale: Double, pid: pid_t,
        options: CaptureRequestOptions
    ) throws -> RawCapture {
        let rects = try secureMaskRects(
            for: SecureMaskRequest(targetPID: pid, kind: .window)
        )
        let captured = try backend.captureWindow(
            windowID: windowID, frame: frame, backingScale: backingScale,
            options: options
        )
        let image = try applyMask(
            rects, to: captured.image,
            mapping: .window(frame: frame)
        )
        return try CaptureCodec.encode(image, options: options, recognizer: ocr)
    }

    func captureDisplayMasked(
        displayID: UInt32, bounds: CGRect, pixelWidth: Int, pixelHeight: Int,
        options: CaptureRequestOptions
    ) throws -> RawCapture {
        let rects = try secureMaskRects(
            for: SecureMaskRequest(targetPID: nil, kind: .display)
        )
        let captured = try backend.captureDisplay(
            displayID: displayID, bounds: bounds,
            pixelWidth: pixelWidth, pixelHeight: pixelHeight, options: options
        )
        let image = try applyMask(
            rects, to: captured.image,
            mapping: .screen(bounds: bounds)
        )
        return try CaptureCodec.encode(image, options: options, recognizer: ocr)
    }

    func captureRegionMasked(
        displayID: UInt32, bounds: CGRect, region: CGRect,
        pixelWidth: Int, pixelHeight: Int, options: CaptureRequestOptions
    ) throws -> RawCapture {
        let rects = try secureMaskRects(
            for: SecureMaskRequest(targetPID: nil, kind: .region)
        )
        let captured = try backend.captureRegion(
            displayID: displayID, bounds: bounds, region: region,
            pixelWidth: pixelWidth, pixelHeight: pixelHeight, options: options
        )
        let image = try applyMask(
            rects, to: captured.image,
            mapping: .screen(bounds: region)
        )
        return try CaptureCodec.encode(image, options: options, recognizer: ocr)
    }

    private enum MaskMapping {
        case window(frame: CGRect)
        case screen(bounds: CGRect)
    }

    private func secureMaskRects(for request: SecureMaskRequest) throws -> [CGRect] {
        switch maskProbe.evaluate(request) {
        case .clear:
            return []
        case .mask(let rects):
            return rects
        case .withhold(let reason):
            throw SecureMaskFailure.denied(reason)
        }
    }

    private func applyMask(
        _ rects: [CGRect], to image: CGImage, mapping: MaskMapping
    ) throws -> CGImage {
        guard !rects.isEmpty else { return image }
        let imageSize = CGSize(width: image.width, height: image.height)
        let pixelRects: [CGRect]
        do {
            switch mapping {
            case .window(let frame):
                pixelRects = try SecureMaskGeometry.windowPixelRects(
                    globalRects: rects, windowFrame: frame, imageSize: imageSize
                )
            case .screen(let bounds):
                pixelRects = try SecureMaskGeometry.screenPixelRects(
                    globalRects: rects, sourceBounds: bounds, imageSize: imageSize
                )
            }
        } catch {
            throw SecureMaskFailure.denied("secure mask geometry could not be resolved")
        }
        do {
            return try SecureMaskImage.blackFill(image, pixelRects: pixelRects)
        } catch {
            throw SecureMaskFailure.denied("secure mask could not be applied")
        }
    }
}
