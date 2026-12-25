import CoreGraphics
import XCTest
@testable import GoldendiveNativeCore

final class SecureMaskGeometryTests: XCTestCase {
    func testWindowPixelMappingAddsPaddingRoundsAndClips() throws {
        let frame = CGRect(x: 100, y: 200, width: 400, height: 300)
        let imageSize = CGSize(width: 800, height: 600)
        let rects = try SecureMaskGeometry.windowPixelRects(
            globalRects: [CGRect(x: 150, y: 250, width: 100, height: 40)],
            windowFrame: frame, imageSize: imageSize
        )
        // Local pixel rect is (100,100)-(300,180); 4pt padding * 2 = 8px.
        XCTAssertEqual(rects, [CGRect(x: 92, y: 92, width: 216, height: 96)])

        let clipped = try SecureMaskGeometry.windowPixelRects(
            globalRects: [CGRect(x: 90, y: 190, width: 20, height: 20)],
            windowFrame: frame, imageSize: imageSize
        )
        XCTAssertEqual(clipped, [CGRect(x: 0, y: 0, width: 28, height: 28)])

        let outside = try SecureMaskGeometry.windowPixelRects(
            globalRects: [CGRect(x: 0, y: 0, width: 10, height: 10)],
            windowFrame: frame, imageSize: imageSize
        )
        XCTAssertTrue(outside.isEmpty)

        let downscaled = try SecureMaskGeometry.windowPixelRects(
            globalRects: [CGRect(x: 150, y: 250, width: 100, height: 40)],
            windowFrame: frame, imageSize: CGSize(width: 200, height: 150)
        )
        XCTAssertEqual(downscaled, [CGRect(x: 23, y: 23, width: 54, height: 24)])
    }

    func testScreenPixelMappingAndInvalidGeometry() throws {
        let bounds = CGRect(x: 100, y: 50, width: 200, height: 100)
        let imageSize = CGSize(width: 400, height: 200)
        let rects = try SecureMaskGeometry.screenPixelRects(
            globalRects: [CGRect(x: 150, y: 75, width: 50, height: 25)],
            sourceBounds: bounds, imageSize: imageSize
        )
        XCTAssertEqual(rects, [CGRect(x: 92, y: 42, width: 116, height: 66)])

        XCTAssertThrowsError(try SecureMaskGeometry.screenPixelRects(
            globalRects: [CGRect(x: 1, y: 1, width: 1, height: 1)],
            sourceBounds: .zero, imageSize: imageSize
        )) { error in
            XCTAssertEqual(error as? SecureMaskGeometryError, .invalidGeometry)
        }
        XCTAssertThrowsError(try SecureMaskGeometry.screenPixelRects(
            globalRects: [CGRect(x: CGFloat.nan, y: 1, width: 1, height: 1)],
            sourceBounds: bounds, imageSize: imageSize
        )) { error in
            XCTAssertEqual(error as? SecureMaskGeometryError, .invalidGeometry)
        }
    }

    func testBlackFillUsesTopLeftPixelCoordinates() throws {
        let image = makeTestImage(width: 4, height: 4)
        let original = samplePixel(image, x: 0, y: 0)
        let masked = try SecureMaskImage.blackFill(
            image, pixelRects: [CGRect(x: 0, y: 0, width: 2, height: 2)]
        )
        XCTAssertTrue(samplePixel(masked, x: 0, y: 0).isBlack)
        XCTAssertTrue(samplePixel(masked, x: 1, y: 1).isBlack)
        XCTAssertEqual(samplePixel(masked, x: 2, y: 0), original)
        XCTAssertEqual(samplePixel(masked, x: 0, y: 2), original)
        XCTAssertEqual(samplePixel(masked, x: 3, y: 3), original)

        let bottomRight = try SecureMaskImage.blackFill(
            image, pixelRects: [CGRect(x: 2, y: 2, width: 2, height: 2)]
        )
        XCTAssertTrue(samplePixel(bottomRight, x: 3, y: 3).isBlack)
        XCTAssertEqual(samplePixel(bottomRight, x: 0, y: 0), original)
        XCTAssertEqual(samplePixel(bottomRight, x: 1, y: 3), original)

        let unchanged = try SecureMaskImage.blackFill(image, pixelRects: [])
        XCTAssertEqual(samplePixel(unchanged, x: 0, y: 0), original)
    }
}
