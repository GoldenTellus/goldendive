import CoreGraphics
import Foundation

public enum SecureMaskGeometryError: Error, Equatable {
    case invalidGeometry
}

/// Maps global-point secure bounds (AX/CG global top-left screen space) into
/// captured image pixels. Window, display and region captures all use the same
/// global-point source rectangle that the captured image covers, so rotation
/// and `max_width` scaling are handled by the actual image dimensions.
public enum SecureMaskGeometry {
    /// Logical padding added around secure bounds before pixel rounding.
    public static let paddingPoints: CGFloat = 4

    public static func windowPixelRects(
        globalRects: [CGRect], windowFrame: CGRect, imageSize: CGSize
    ) throws -> [CGRect] {
        try pixelRects(
            globalRects: globalRects, sourceBounds: windowFrame, imageSize: imageSize
        )
    }

    public static func screenPixelRects(
        globalRects: [CGRect], sourceBounds: CGRect, imageSize: CGSize
    ) throws -> [CGRect] {
        try pixelRects(
            globalRects: globalRects, sourceBounds: sourceBounds, imageSize: imageSize
        )
    }

    private static func pixelRects(
        globalRects: [CGRect], sourceBounds: CGRect, imageSize: CGSize
    ) throws -> [CGRect] {
        guard !globalRects.isEmpty else { return [] }
        guard sourceBounds.width > 0, sourceBounds.height > 0,
              sourceBounds.minX.isFinite, sourceBounds.minY.isFinite,
              sourceBounds.maxX.isFinite, sourceBounds.maxY.isFinite,
              imageSize.width >= 1, imageSize.height >= 1,
              imageSize.width.isFinite, imageSize.height.isFinite else {
            throw SecureMaskGeometryError.invalidGeometry
        }
        let scaleX = imageSize.width / sourceBounds.width
        let scaleY = imageSize.height / sourceBounds.height
        let padX = max(2, ceil(paddingPoints * scaleX))
        let padY = max(2, ceil(paddingPoints * scaleY))
        let imageRect = CGRect(origin: .zero, size: imageSize)
        return try globalRects.map { rect in
            guard rect.width > 0, rect.height > 0,
                  rect.minX.isFinite, rect.minY.isFinite,
                  rect.maxX.isFinite, rect.maxY.isFinite else {
                throw SecureMaskGeometryError.invalidGeometry
            }
            let minX = floor((rect.minX - sourceBounds.minX) * scaleX - padX)
            let minY = floor((rect.minY - sourceBounds.minY) * scaleY - padY)
            let maxX = ceil((rect.maxX - sourceBounds.minX) * scaleX + padX)
            let maxY = ceil((rect.maxY - sourceBounds.minY) * scaleY + padY)
            let raw = CGRect(x: minX, y: minY, width: maxX - minX, height: maxY - minY)
            return raw.intersection(imageRect)
        }.filter { !$0.isNull && $0.width >= 1 && $0.height >= 1 }
    }
}
