import CoreGraphics
import Foundation
import ScreenCaptureKit

/// Unencoded capture result. Secure-field masking is applied to this image
/// before `CaptureCodec` encodes/hashes/OCRs it.
public struct CapturedImage: @unchecked Sendable {
    public let image: CGImage

    public var width: Int { image.width }
    public var height: Int { image.height }

    public init(image: CGImage) {
        self.image = image
    }
}

public protocol ScreenCaptureBackend {
    func captureWindow(
        windowID: UInt32, frame: CGRect, backingScale: Double,
        options: CaptureRequestOptions
    ) throws -> CapturedImage
    func captureDisplay(
        displayID: UInt32, bounds: CGRect, pixelWidth: Int, pixelHeight: Int,
        options: CaptureRequestOptions
    ) throws -> CapturedImage
    func captureRegion(
        displayID: UInt32, bounds: CGRect, region: CGRect,
        pixelWidth: Int, pixelHeight: Int, options: CaptureRequestOptions
    ) throws -> CapturedImage
}

private final class CaptureResultBox<T>: @unchecked Sendable {
    var value: Result<T, Error>?
}

private struct WindowCaptureTask: Sendable {
    let windowID: UInt32
    let frame: CGRect
    let scale: Double
    let options: CaptureRequestOptions
}

private struct DisplayCaptureTask: Sendable {
    let displayID: UInt32
    let bounds: CGRect
    let region: CGRect?
    let pixelWidth: Int
    let pixelHeight: Int
    let options: CaptureRequestOptions
}

public final class SystemScreenCaptureBackend: ScreenCaptureBackend {
    public init() {}

    public func captureWindow(
        windowID: UInt32, frame: CGRect, backingScale: Double,
        options: CaptureRequestOptions
    ) throws -> CapturedImage {
        try checkPermission()
        let task = WindowCaptureTask(
            windowID: windowID, frame: frame, scale: backingScale, options: options
        )
        return try SystemScreenCaptureBackend.runSync {
            try await SystemScreenCaptureBackend.captureWindowTask(task)
        }
    }

    public func captureDisplay(
        displayID: UInt32, bounds: CGRect, pixelWidth: Int, pixelHeight: Int,
        options: CaptureRequestOptions
    ) throws -> CapturedImage {
        try checkPermission()
        let task = DisplayCaptureTask(
            displayID: displayID, bounds: bounds, region: nil,
            pixelWidth: pixelWidth, pixelHeight: pixelHeight, options: options
        )
        return try SystemScreenCaptureBackend.runSync {
            try await SystemScreenCaptureBackend.captureDisplayTask(task)
        }
    }

    public func captureRegion(
        displayID: UInt32, bounds: CGRect, region: CGRect,
        pixelWidth: Int, pixelHeight: Int, options: CaptureRequestOptions
    ) throws -> CapturedImage {
        try checkPermission()
        let task = DisplayCaptureTask(
            displayID: displayID, bounds: bounds, region: region,
            pixelWidth: pixelWidth, pixelHeight: pixelHeight, options: options
        )
        return try SystemScreenCaptureBackend.runSync {
            try await SystemScreenCaptureBackend.captureDisplayTask(task)
        }
    }

    private func checkPermission() throws {
        guard CGPreflightScreenCaptureAccess() else { throw CaptureError.permission }
    }

    private static func runSync<T: Sendable>(
        _ operation: @escaping @Sendable () async throws -> T
    ) throws -> T {
        let semaphore = DispatchSemaphore(value: 0)
        let box = CaptureResultBox<T>()
        Task.detached(priority: .userInitiated) {
            do {
                box.value = .success(try await operation())
            } catch {
                box.value = .failure(error)
            }
            semaphore.signal()
        }
        if semaphore.wait(timeout: .now() + 20) == .timedOut {
            throw CaptureError.timeout("capture timed out after 20s")
        }
        guard let value = box.value else {
            throw CaptureError.failed("capture task finished without a result")
        }
        return try value.get()
    }

    private static func captureWindowTask(_ task: WindowCaptureTask) async throws -> CapturedImage {
        let content = try await shareableContent()
        guard let window = content.windows.first(where: { $0.windowID == task.windowID }) else {
            throw CaptureError.notFound(
                "window \(task.windowID) was not found by ScreenCaptureKit"
            )
        }
        let native = CGSize(
            width: task.frame.width * task.scale,
            height: task.frame.height * task.scale
        )
        let target = CaptureGeometry.scaledSize(native: native, maxWidth: task.options.maxWidth)
        let config = SCStreamConfiguration()
        config.width = max(1, Int(target.width))
        config.height = max(1, Int(target.height))
        config.showsCursor = false
        config.capturesAudio = false
        config.ignoreShadowsSingleWindow = true
        let filter = SCContentFilter(desktopIndependentWindow: window)
        let image = try await captureWithRetry(
            filter: filter, config: config, label: "window \(task.windowID)"
        )
        return CapturedImage(image: image)
    }

    private static func captureDisplayTask(_ task: DisplayCaptureTask) async throws -> CapturedImage {
        let content = try await shareableContent()
        guard let display = content.displays.first(where: { $0.displayID == task.displayID }) else {
            throw CaptureError.notFound(
                "display \(task.displayID) was not found by ScreenCaptureKit"
            )
        }
        let filter = SCContentFilter(display: display, excludingWindows: [])
        let config = SCStreamConfiguration()
        config.showsCursor = false
        config.capturesAudio = false
        if let region = task.region {
            config.width = max(1, task.pixelWidth)
            config.height = max(1, task.pixelHeight)
            let image = try await captureWithRetry(
                filter: filter, config: config, label: "display \(task.displayID)"
            )
            guard let crop = CaptureGeometry.cropRect(
                region: region, displayBounds: task.bounds,
                capturePixelSize: CGSize(width: image.width, height: image.height)
            ), let cropped = image.cropping(to: crop) else {
                throw CaptureError.invalidArgs("region must lie within display \(task.displayID)")
            }
            let scaled = CaptureCodec.scaleDownIfNeeded(
                cropped, maxWidth: task.options.maxWidth
            )
            return CapturedImage(image: scaled)
        }
        let target = CaptureGeometry.scaledSize(
            native: CGSize(width: task.pixelWidth, height: task.pixelHeight),
            maxWidth: task.options.maxWidth
        )
        config.width = max(1, Int(target.width))
        config.height = max(1, Int(target.height))
        let image = try await captureWithRetry(
            filter: filter, config: config, label: "display \(task.displayID)"
        )
        return CapturedImage(image: image)
    }

    private static func shareableContent() async throws -> SCShareableContent {
        do {
            return try await SCShareableContent.excludingDesktopWindows(
                false, onScreenWindowsOnly: false
            )
        } catch {
            throw CaptureError.failed(
                "ScreenCaptureKit enumeration failed: \(error.localizedDescription)"
            )
        }
    }

    private static func captureWithRetry(
        filter: SCContentFilter, config: SCStreamConfiguration, label: String
    ) async throws -> CGImage {
        do {
            return try await SCScreenshotManager.captureImage(
                contentFilter: filter, configuration: config
            )
        } catch {
            try? await Task.sleep(nanoseconds: 150_000_000)
            do {
                return try await SCScreenshotManager.captureImage(
                    contentFilter: filter, configuration: config
                )
            } catch let retryError {
                throw CaptureError.failed(
                    "\(label) could not be captured (it may be off screen, hidden, or on another Space): "
                        + retryError.localizedDescription
                )
            }
        }
    }

}
