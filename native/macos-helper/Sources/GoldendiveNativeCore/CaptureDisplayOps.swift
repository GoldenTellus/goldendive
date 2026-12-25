import CoreGraphics
import Foundation

extension CaptureService {
    func captureScreenshot(
        id: UInt64, fields: [String: Any], screenRecording: Bool
    ) throws -> Reply {
        let hasRegion = CaptureService.hasRegionFields(fields)
        let hasDisplay = fields["display"] != nil || fields["display_id"] != nil
            || fields["displayId"] != nil
        let hasWindow = fields["window"] != nil || fields["window_id"] != nil
            || fields["wid"] != nil || fields["app"] != nil
        if hasRegion {
            return try captureRegionOp(id: id, fields: fields, screenRecording: screenRecording)
        }
        if hasDisplay || !hasWindow {
            return try captureDisplayOp(
                id: id, fields: fields, screenRecording: screenRecording
            )
        }
        let options = try CaptureRequestOptions.parse(fields)
        let path = try CaptureEncoding.parsePath(fields)
        let explicitWindow = try InputRequest.windowID(fields)
        guard screenRecording else {
            throw HelperOpError.permission("screen recording permission is not granted")
        }
        let target = try resolveWindowTarget(fields: fields, explicitID: explicitWindow)
        let capture = try captureWindowMasked(
            windowID: target.window.id, frame: target.window.frame,
            backingScale: target.window.scale, pid: target.window.pid, options: options
        )
        var payload = try CaptureEncoding.payload(capture: capture, options: options, path: path)
        payload["window"] = Int(target.window.id)
        payload["windowId"] = Int(target.window.id)
        payload["origin"] = [
            Double(target.window.frame.origin.x), Double(target.window.frame.origin.y)
        ]
        payload["scale"] = CaptureGeometry.effectiveScale(
            pixelWidth: capture.width, pointWidth: Double(target.window.frame.width)
        )
        payload["app"] = target.app.name
        payload["pid"] = Int(target.app.pid)
        if let displayID = target.window.displayID { payload["display_id"] = Int(displayID) }
        return Reply.success(id: id, payload: payload)
    }

    func captureDisplayOp(
        id: UInt64, fields: [String: Any], screenRecording: Bool
    ) throws -> Reply {
        let options = try CaptureRequestOptions.parse(fields)
        let path = try CaptureEncoding.parsePath(fields)
        let requestedID = try CaptureService.parseDisplayID(fields)
        guard screenRecording else {
            throw HelperOpError.permission("screen recording permission is not granted")
        }
        let display = try resolveDisplay(requestedID)
        let capture = try captureDisplayMasked(
            displayID: display.id, bounds: display.bounds,
            pixelWidth: display.pixelWidth, pixelHeight: display.pixelHeight,
            options: options
        )
        var payload = try CaptureEncoding.payload(capture: capture, options: options, path: path)
        payload["display_id"] = Int(display.id)
        payload["origin"] = [Double(display.bounds.origin.x), Double(display.bounds.origin.y)]
        payload["scale"] = CaptureGeometry.effectiveScale(
            pixelWidth: capture.width, pointWidth: Double(display.bounds.width)
        )
        payload["display_scale"] = display.scale
        payload["rotation"] = display.rotation
        payload["display_name"] = HelperText.sanitize(display.name, limit: 80)
        return Reply.success(id: id, payload: payload)
    }

    func captureRegionOp(
        id: UInt64, fields: [String: Any], screenRecording: Bool
    ) throws -> Reply {
        let options = try CaptureRequestOptions.parse(fields)
        let path = try CaptureEncoding.parsePath(fields)
        let region = try CaptureService.parseRegion(fields)
        let requestedID = try CaptureService.parseDisplayID(fields)
        guard screenRecording else {
            throw HelperOpError.permission("screen recording permission is not granted")
        }
        let display: DisplayInfo
        if let requestedID {
            display = try resolveDisplay(requestedID)
            guard CaptureGeometry.regionContained(
                inRegion: region, displayBounds: display.bounds
            ) else {
                throw HelperOpError.invalidArgs(
                    "region must lie within display \(requestedID)"
                )
            }
        } else {
            guard let candidate = displays.displayContaining(region),
                  CaptureGeometry.regionContained(
                    inRegion: region, displayBounds: candidate.bounds
                  ) else {
                throw HelperOpError.invalidArgs("region must lie within one display")
            }
            display = candidate
        }
        let capture = try captureRegionMasked(
            displayID: display.id, bounds: display.bounds, region: region,
            pixelWidth: display.pixelWidth, pixelHeight: display.pixelHeight,
            options: options
        )
        var payload = try CaptureEncoding.payload(capture: capture, options: options, path: path)
        payload["display_id"] = Int(display.id)
        payload["origin"] = [Double(region.origin.x), Double(region.origin.y)]
        payload["region"] = [
            Double(region.origin.x), Double(region.origin.y),
            Double(region.width), Double(region.height)
        ]
        payload["scale"] = CaptureGeometry.effectiveScale(
            pixelWidth: capture.width, pointWidth: Double(region.width)
        )
        payload["display_scale"] = display.scale
        payload["rotation"] = display.rotation
        payload["display_origin"] = [
            Double(display.bounds.origin.x), Double(display.bounds.origin.y)
        ]
        return Reply.success(id: id, payload: payload)
    }

}
