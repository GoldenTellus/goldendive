import CoreGraphics
import Foundation

/// Window-local pixel <-> global screen point conversion. Global points use the
/// CoreGraphics top-left origin (same space as CGDisplayBounds / CGWindowList).
public enum InputCoordinates {
    public static func windowLocalPixelToGlobal(
        pixelPoint: CGPoint, windowFrame: CGRect, frameSize: CGSize
    ) -> CGPoint {
        guard frameSize.width > 0, frameSize.height > 0 else {
            return CGPoint(x: windowFrame.minX + pixelPoint.x, y: windowFrame.minY + pixelPoint.y)
        }
        let sx = windowFrame.width / frameSize.width
        let sy = windowFrame.height / frameSize.height
        return CGPoint(
            x: windowFrame.minX + pixelPoint.x * sx,
            y: windowFrame.minY + pixelPoint.y * sy
        )
    }

    public static func globalToWindowLocalPixel(
        globalPoint: CGPoint, windowFrame: CGRect, frameSize: CGSize
    ) -> CGPoint? {
        guard windowFrame.width > 0, windowFrame.height > 0,
              frameSize.width > 0, frameSize.height > 0 else { return nil }
        let sx = frameSize.width / windowFrame.width
        let sy = frameSize.height / windowFrame.height
        return CGPoint(
            x: (globalPoint.x - windowFrame.minX) * sx,
            y: (globalPoint.y - windowFrame.minY) * sy
        )
    }

    /// Converts a request coordinate into global points. When `size` is given the
    /// pair is in the pixel space of the window's last captured frame; otherwise
    /// it is already in global screen points.
    public static func resolveGlobalPoint(
        point: CGPoint, windowFrame: CGRect?, frameSize: CGSize?
    ) -> CGPoint {
        guard let windowFrame, let frameSize else { return point }
        return windowLocalPixelToGlobal(
            pixelPoint: point, windowFrame: windowFrame, frameSize: frameSize
        )
    }
}

/// Capture sizing and region/crop math shared by the window and display capture
/// paths. All inputs are in points unless a name explicitly says pixels.
public enum CaptureGeometry {
    public static func scaledSize(native: CGSize, maxWidth: Int?) -> CGSize {
        guard native.width >= 1, native.height >= 1 else {
            return CGSize(width: 1, height: 1)
        }
        let width = max(1, native.width.rounded())
        let height = max(1, native.height.rounded())
        guard let maxWidth, maxWidth > 0, width > CGFloat(maxWidth) else {
            return CGSize(width: width, height: height)
        }
        let ratio = CGFloat(maxWidth) / width
        return CGSize(
            width: CGFloat(maxWidth),
            height: max(1, (height * ratio).rounded())
        )
    }

    public static func effectiveScale(pixelWidth: Int, pointWidth: Double) -> Double {
        guard pointWidth > 0 else { return 1 }
        return Double(pixelWidth) / pointWidth
    }

    public static func regionContained(inRegion region: CGRect, displayBounds: CGRect) -> Bool {
        let eps = 0.5
        return region.minX >= displayBounds.minX - eps
            && region.minY >= displayBounds.minY - eps
            && region.maxX <= displayBounds.maxX + eps
            && region.maxY <= displayBounds.maxY + eps
    }

    /// Maps a global-point region inside `displayBounds` into pixel coordinates
    /// of a captured display image. Uses the actual capture dimensions so
    /// rotation and downscaling stay consistent with the pixels returned.
    public static func cropRect(
        region: CGRect,
        displayBounds: CGRect,
        capturePixelSize: CGSize
    ) -> CGRect? {
        guard displayBounds.width > 0, displayBounds.height > 0,
              capturePixelSize.width >= 1, capturePixelSize.height >= 1,
              regionContained(inRegion: region, displayBounds: displayBounds) else {
            return nil
        }
        let scaleX = capturePixelSize.width / displayBounds.width
        let scaleY = capturePixelSize.height / displayBounds.height
        let localX = (region.minX - displayBounds.minX) * scaleX
        let localY = (region.minY - displayBounds.minY) * scaleY
        let width = region.width * scaleX
        let height = region.height * scaleY
        let x = min(max(0, localX.rounded()), capturePixelSize.width - 1)
        let y = min(max(0, localY.rounded()), capturePixelSize.height - 1)
        let w = min(max(1, width.rounded()), capturePixelSize.width - x)
        let h = min(max(1, height.rounded()), capturePixelSize.height - y)
        return CGRect(x: x, y: y, width: w, height: h)
    }
}
