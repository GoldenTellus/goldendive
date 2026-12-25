import ApplicationServices
import CoreGraphics
import Foundation
import ImageIO
@testable import GoldendiveNativeCore

final class StubSecureMaskProbe: SecureMaskProbe {
    var decision: SecureMaskDecision
    private(set) var requests: [SecureMaskRequest] = []

    init(decision: SecureMaskDecision = .clear) {
        self.decision = decision
    }

    func evaluate(_ request: SecureMaskRequest) -> SecureMaskDecision {
        requests.append(request)
        return decision
    }
}

struct ClosureOCRRecognizer: OCRRecognizing {
    let handle: (CGImage) throws -> [OCRLine]

    func recognizeText(_ image: CGImage) throws -> [OCRLine] {
        try handle(image)
    }
}

final class StubOCRRecognizer: OCRRecognizing {
    var lines: [OCRLine]
    var error: Error?
    private(set) var images: [CGImage] = []

    init(lines: [OCRLine] = []) {
        self.lines = lines
    }

    func recognizeText(_ image: CGImage) throws -> [OCRLine] {
        if let error { throw error }
        images.append(image)
        return lines
    }
}

struct RGBAPixel: Equatable {
    let r: UInt8
    let g: UInt8
    let b: UInt8
    let a: UInt8

    var isBlack: Bool { r == 0 && g == 0 && b == 0 && a == 255 }
}

func makeTestImage(
    width: Int, height: Int, r: CGFloat = 0.85, g: CGFloat = 0.55, b: CGFloat = 0.25
) -> CGImage {
    let context = CGContext(
        data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    )!
    let color = CGColor(
        colorSpace: CGColorSpaceCreateDeviceRGB(), components: [r, g, b, 1]
    )!
    context.setFillColor(color)
    context.fill(CGRect(x: 0, y: 0, width: width, height: height))
    return context.makeImage()!
}

func samplePixel(_ image: CGImage, x: Int, y: Int) -> RGBAPixel {
    let context = CGContext(
        data: nil, width: image.width, height: image.height, bitsPerComponent: 8,
        bytesPerRow: image.width * 4, space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    )!
    context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    let buffer = context.data!.assumingMemoryBound(to: UInt8.self)
    let index = (y * image.width + x) * 4
    return RGBAPixel(
        r: buffer[index], g: buffer[index + 1], b: buffer[index + 2], a: buffer[index + 3]
    )
}

func decodeTestImage(_ data: Data) -> CGImage? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
    return CGImageSourceCreateImageAtIndex(source, 0, nil)
}

func axPoint(_ point: CGPoint) -> AXAttributeRead {
    var value = point
    guard let ax = AXValueCreate(.cgPoint, &value) else { return .absent }
    return .value(ax as AnyObject)
}

func axSize(_ size: CGSize) -> AXAttributeRead {
    var value = size
    guard let ax = AXValueCreate(.cgSize, &value) else { return .absent }
    return .value(ax as AnyObject)
}
