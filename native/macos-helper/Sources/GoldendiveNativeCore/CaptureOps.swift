import CoreGraphics
import Foundation

public struct CaptureService {
    let displays: DisplayCatalog
    let windows: WindowListing
    let apps: RunningApps
    let backend: ScreenCaptureBackend
    let maskProbe: SecureMaskProbe
    let ocr: OCRRecognizing

    public init(
        displays: DisplayCatalog = SystemDisplayCatalog(),
        windows: WindowListing = SystemWindowListing(),
        apps: RunningApps = SystemRunningApps(),
        backend: ScreenCaptureBackend = SystemScreenCaptureBackend(),
        maskProbe: SecureMaskProbe = SystemSecureMaskProbe(),
        ocr: OCRRecognizing = SystemOCRRecognizer()
    ) {
        self.displays = displays
        self.windows = windows
        self.apps = apps
        self.backend = backend
        self.maskProbe = maskProbe
        self.ocr = ocr
    }

    public func handleDisplays(id: UInt64, fields: [String: Any]) -> Reply {
        let all = displays.displays()
        return Reply.success(id: id, payload: [
            "displays": all.map { $0.jsonObject() },
            "count": all.count,
            "main_display_id": Int(all.first(where: \.main)?.id ?? all.first?.id ?? 0),
            "coordinate_space": "global points, top-left origin (CGDisplayBounds)",
            "source": "CoreGraphics"
        ])
    }

    public func handleMirrorStatus(id: UInt64, fields: [String: Any]) -> Reply {
        let all = displays.displays()
        var payload = DisplayMirroring.mirrorStatusPayload(displays: all)
        payload["display_ids"] = all.map { Int($0.id) }
        payload["groups"] = payload["mirror_groups"]
        return Reply.success(id: id, payload: payload)
    }

    public func handleFrame(id: UInt64, fields: [String: Any], screenRecording: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("frame requires a non-empty string 'app'")
            }
            if let rawStream = fields["stream"] {
                guard let stream = JSONSupport.bool(rawStream) else {
                    throw HelperOpError.invalidArgs("stream must be a boolean")
                }
                if stream {
                    throw HelperOpError.unsupported(
                        "frame streaming is not implemented; poll frame without stream"
                    )
                }
            }
            let options = try CaptureRequestOptions.parse(fields)
            let path = try CaptureEncoding.parsePath(fields)
            let explicitWindow = try InputRequest.windowID(fields)
            guard screenRecording else {
                throw HelperOpError.permission("screen recording permission is not granted")
            }
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            let window = try resolveWindow(app: app, explicitID: explicitWindow)
            let capture = try captureWindowMasked(
                windowID: window.id, frame: window.frame,
                backingScale: window.scale, pid: window.pid, options: options
            )
            var payload = try CaptureEncoding.payload(
                capture: capture, options: options, path: path
            )
            payload["window"] = Int(window.id)
            payload["windowId"] = Int(window.id)
            payload["origin"] = [Double(window.frame.origin.x), Double(window.frame.origin.y)]
            payload["scale"] = CaptureGeometry.effectiveScale(
                pixelWidth: capture.width, pointWidth: Double(window.frame.width)
            )
            payload["app"] = app.name
            payload["pid"] = Int(app.pid)
            if let displayID = window.displayID { payload["display_id"] = Int(displayID) }
            return Reply.success(id: id, payload: payload)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch let error as CaptureError {
            return error.helperError().reply(id: id)
        } catch {
            return HelperOpError.failed("frame capture failed").reply(id: id)
        }
    }

    public func handleHash(id: UInt64, fields: [String: Any], screenRecording: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("hash requires a non-empty string 'app'")
            }
            let explicitWindow = try InputRequest.windowID(fields)
            guard screenRecording else {
                throw HelperOpError.permission("screen recording permission is not granted")
            }
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            let window = try resolveWindow(app: app, explicitID: explicitWindow)
            let capture = try captureWindowMasked(
                windowID: window.id, frame: window.frame, backingScale: window.scale,
                pid: window.pid, options: CaptureRequestOptions(format: .png)
            )
            var payload: [String: Any] = [
                "hash": capture.hash,
                "width": capture.width,
                "height": capture.height,
                "window": Int(window.id),
                "windowId": Int(window.id),
                "app": app.name,
                "pid": Int(app.pid)
            ]
            if let displayID = window.displayID { payload["display_id"] = Int(displayID) }
            return Reply.success(id: id, payload: payload)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch let error as CaptureError {
            return error.helperError().reply(id: id)
        } catch {
            return HelperOpError.failed("hash capture failed").reply(id: id)
        }
    }

    public func handleCapture(
        id: UInt64, op: String, fields: [String: Any], screenRecording: Bool
    ) -> Reply {
        do {
            switch op {
            case "fullscreen", "display_frame":
                return try captureDisplayOp(
                    id: id, fields: fields, screenRecording: screenRecording
                )
            case "region":
                return try captureRegionOp(
                    id: id, fields: fields, screenRecording: screenRecording
                )
            case "screenshot":
                return try captureScreenshot(
                    id: id, fields: fields, screenRecording: screenRecording
                )
            default:
                throw HelperOpError.unsupported("unknown capture op: \(op)")
            }
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch let error as CaptureError {
            return error.helperError().reply(id: id)
        } catch {
            return HelperOpError.failed("capture failed").reply(id: id)
        }
    }

    // MARK: target resolution helpers

    func resolveWindow(app: AppInfo, explicitID: UInt32?) throws -> WindowInfo {
        if let explicitID {
            guard let window = windows.window(id: explicitID) else {
                throw HelperOpError.notFound("window \(explicitID) is gone; take a new screenshot")
            }
            guard window.pid == app.pid else {
                throw HelperOpError.notFound("window \(explicitID) does not belong to \(app.name)")
            }
            return window
        }
        guard let window = windows.mainWindow(pid: app.pid, appHint: app.name) else {
            throw HelperOpError.notFound("no window for \(app.name)")
        }
        return window
    }

    func resolveWindowTarget(
        fields: [String: Any], explicitID: UInt32?
    ) throws -> (app: AppInfo, window: WindowInfo) {
        if let rawApp = fields["app"] {
            guard let query = rawApp as? String,
                  !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("app must be a non-empty string")
            }
            let app = try HelperOpError.resolveApp(
                query.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            return (app, try resolveWindow(app: app, explicitID: explicitID))
        }
        guard let explicitID else {
            throw HelperOpError.invalidArgs("screenshot requires app, window or display")
        }
        guard let window = windows.window(id: explicitID) else {
            throw HelperOpError.notFound("window \(explicitID) is gone; take a new screenshot")
        }
        let info = apps.info(pid: window.pid)
        let app = info ?? AppInfo(pid: window.pid, name: window.app)
        return (app, window)
    }

    func resolveDisplay(_ requestedID: UInt32?) throws -> DisplayInfo {
        if let requestedID {
            guard let display = displays.display(id: requestedID) else {
                throw HelperOpError.notFound("display \(requestedID) is not available")
            }
            return display
        }
        guard let main = displays.mainDisplay() else {
            throw HelperOpError.failed("no displays are available")
        }
        return main
    }

    static func parseDisplayID(_ fields: [String: Any]) throws -> UInt32? {
        for key in ["display", "display_id", "displayId", "displayID"] {
            guard let raw = fields[key] else { continue }
            guard let value = JSONSupport.uint32(raw) else {
                throw HelperOpError.invalidArgs("\(key) must be a non-negative integer")
            }
            return value
        }
        return nil
    }

    static func hasRegionFields(_ fields: [String: Any]) -> Bool {
        fields["region"] != nil || fields["rect"] != nil || fields["x"] != nil
            || fields["y"] != nil || fields["width"] != nil || fields["height"] != nil
    }

    static func parseRegion(_ fields: [String: Any]) throws -> CGRect {
        if let raw = fields["region"] ?? fields["rect"] {
            guard let rect = JSONSupport.rect(raw) else {
                throw HelperOpError.invalidArgs(
                    "region must be [x, y, width, height] or {x, y, width, height}"
                )
            }
            return rect
        }
        if let x = JSONSupport.double(fields["x"]),
           let y = JSONSupport.double(fields["y"]),
           let width = JSONSupport.double(fields["width"]),
           let height = JSONSupport.double(fields["height"]),
           width > 0, height > 0 {
            return CGRect(x: x, y: y, width: width, height: height)
        }
        throw HelperOpError.invalidArgs(
            "region requires region/rect or numeric x, y, width and height"
        )
    }
}
