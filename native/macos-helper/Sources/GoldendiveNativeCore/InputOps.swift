import CoreGraphics
import Foundation

public struct InputService {
    let apps: RunningApps
    let windows: WindowListing
    let captures: AXCaptureStore
    let live: AXLiveBackend
    let backend: InputBackend
    let session: SessionProbing
    public let clicked: ClickedTargetStore
    let axOps: AXLiveOps

    public init(
        apps: RunningApps = SystemRunningApps(),
        windows: WindowListing = SystemWindowListing(),
        captures: AXCaptureStore = AXCaptureStore(),
        live: AXLiveBackend = SystemAXLiveBackend(),
        backend: InputBackend = SystemInputBackend(),
        session: SessionProbing = SystemSessionProbe(),
        clicked: ClickedTargetStore = ClickedTargetStore()
    ) {
        self.apps = apps
        self.windows = windows
        self.captures = captures
        self.live = live
        self.backend = backend
        self.session = session
        self.clicked = clicked
        self.axOps = AXLiveOps(apps: apps, captures: captures, live: live)
    }

    public func reset() {
        clicked.reset()
    }

    public func handleClick(id: UInt64, fields: [String: Any], accessibility: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("app is required and must be a non-empty string")
            }
            let target = try InputService.parseClickTarget(fields)
            let button = try InputRequest.button(fields)
            let count = try InputRequest.count(fields)
            let holdMs = try InputRequest.holdMs(fields)
            let flags = try InputRequest.modifiers(fields)
            let route = try InputRequest.route(fields)
            _ = try prepareInput(accessibility: accessibility)
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            switch target {
            case .element(let rawTarget, let captureID):
                var targetFields = fields
                if fields["target"] == nil {
                    targetFields["target"] = rawTarget
                }
                if let captureID { targetFields["capture_id"] = captureID }
                let resolved = try axOps.resolveTarget(pid: app.pid, fields: targetFields)
                if let payload = try performElementClick(
                    app: app, resolved: resolved, button: button, count: count,
                    holdMs: holdMs, flags: flags, route: route, fields: fields
                ) {
                    return Reply.success(id: id, payload: payload)
                }
            case .point(let point):
                let resolved = try InputRequest.resolveGlobalPoint(
                    point, app: app, fields: fields, windows: windows
                )
                let inputContext = try makeContext(
                    app: app, window: resolved.window, route: route
                )
                let plan = MousePlan.click(
                    at: resolved.point, button: button, count: count,
                    holdMs: holdMs, flagsRaw: flags
                )
                try execute(plan, context: inputContext)
                recordCoordinateClick(pid: app.pid, point: resolved.point)
                var payload: [String: Any] = [
                    "app": app.name, "pid": Int(app.pid),
                    "x": Double(resolved.point.x), "y": Double(resolved.point.y),
                    "button": button.rawValue, "count": count, "hold_ms": holdMs,
                    "route": route.rawValue,
                    "via": route == .foreground ? "hid-events" : "pid-events",
                    "effect": "unverifiable"
                ]
                if let window = resolved.window {
                    payload["window"] = Int(window.id)
                    payload["windowId"] = Int(window.id)
                }
                return Reply.success(id: id, payload: payload)
            }
            throw HelperOpError.failed("click could not be delivered")
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    enum ClickTarget {
        case element(Any, String?)
        case point(CGPoint)
    }

    static func parseClickTarget(_ fields: [String: Any]) throws -> ClickTarget {
        if let raw = fields["target"] {
            if let index = JSONSupport.int(raw), index >= 1 {
                return .element(index, nil)
            }
            if let token = raw as? String, AXCaptureToken.parse(token) != nil {
                return .element(token, nil)
            }
            if let point = JSONSupport.point(raw) {
                return .point(point)
            }
            throw HelperOpError.invalidArgs("click target must be an element index or [x, y]")
        }
        if let rawIndex = fields["index"] {
            guard let index = JSONSupport.int(rawIndex), index >= 1 else {
                throw HelperOpError.invalidArgs("click target must be an element index or [x, y]")
            }
            let capture = fields["capture_id"] as? String
            return .element(index, capture)
        }
        if let x = JSONSupport.double(fields["x"]), let y = JSONSupport.double(fields["y"]) {
            return .point(CGPoint(x: x, y: y))
        }
        throw HelperOpError.invalidArgs("click requires target index or [x, y]")
    }

    // MARK: shared execution helpers

    func prepareInput(accessibility: Bool) throws {
        guard accessibility else {
            throw HelperOpError.permission("accessibility permission is not granted")
        }
        try HelperOpError.checkSession(session)
        if backend.secureEventInputEnabled() {
            throw HelperOpError.denied("secure event input is enabled; refusing synthetic input")
        }
    }

    func makeContext(
        app: AppInfo, window: WindowInfo?, route: InputRoute
    ) throws -> InputExecutionContext {
        if route == .foreground, backend.frontmostPID() != app.pid {
            throw HelperOpError.needsFocus(
                "\(app.name) is not frontmost; foreground route would reach another app"
            )
        }
        return InputExecutionContext(
            pid: app.pid, windowID: window?.id, windowFrame: window?.frame, route: route
        )
    }

    func execute(_ plan: [PlannedMouseStep], context: InputExecutionContext) throws {
        for step in plan {
            if case .pause(let ms) = step {
                backend.pause(milliseconds: ms)
                continue
            }
            guard backend.postMouseStep(step, context: context) else {
                throw HelperOpError.failed("failed to post a pointer event")
            }
        }
    }

    func performElementClick(
        app: AppInfo, resolved: AXResolvedTarget, button: MouseButtonKind,
        count: Int, holdMs: Int, flags: UInt64, route: InputRoute,
        fields: [String: Any]
    ) throws -> [String: Any]? {
        let element = resolved.element
        if element.isMenuBarItem {
            throw HelperOpError.denied(
                "menu bar items are not clicked; use a keyboard shortcut"
            )
        }
        let actions = live.actions(of: element)
        var via: String?
        var performedAction: String?
        do {
            if button == .left, count == 1, actions.contains("AXPress") {
                if try live.perform(action: "AXPress", on: element) {
                    via = "ax-press"
                    performedAction = "AXPress"
                }
            } else if button == .left, count == 1, element.isEditableField {
                if try live.setFocused(element) {
                    via = "ax-focus"
                    performedAction = "AXFocus"
                }
            } else if button == .right, actions.contains("AXShowMenu") {
                if try live.perform(action: "AXShowMenu", on: element) {
                    via = "ax-menu"
                    performedAction = "AXShowMenu"
                }
            } else if count >= 2, actions.contains("AXOpen") {
                if try live.perform(action: "AXOpen", on: element) {
                    via = "ax-open"
                    performedAction = "AXOpen"
                }
            }
        } catch AXLiveError.permission {
            throw HelperOpError.permission("accessibility permission is not granted")
        }
        recordElementClick(pid: app.pid, element: element)
        if let via, let performedAction {
            return [
                "app": app.name, "pid": Int(app.pid), "n": resolved.index,
                "capture_id": resolved.captureID, "table": resolved.table,
                "action": performedAction, "via": via, "effect": "unverifiable"
            ]
        }
        guard let frame = element.frame else {
            throw HelperOpError.notFound("element \(resolved.index) has no position/size")
        }
        let center = CGPoint(x: frame.x + frame.width / 2, y: frame.y + frame.height / 2)
        let window = InputRequest.window(
            containing: center, app: app, fields: fields, windows: windows
        )
        let context = try makeContext(app: app, window: window, route: route)
        let plan = MousePlan.click(
            at: center, button: button, count: count, holdMs: holdMs, flagsRaw: flags
        )
        try execute(plan, context: context)
        var payload: [String: Any] = [
            "app": app.name, "pid": Int(app.pid), "n": resolved.index,
            "capture_id": resolved.captureID, "table": resolved.table,
            "x": Double(center.x), "y": Double(center.y),
            "button": button.rawValue, "count": count, "hold_ms": holdMs,
            "route": route.rawValue,
            "via": route == .foreground ? "hid-events" : "pid-events",
            "effect": "unverifiable"
        ]
        if let window { payload["window"] = Int(window.id) }
        return payload
    }

    func recordElementClick(pid: pid_t, element: AXLiveElement) {
        var chain: [AXLiveElement] = []
        var current: AXLiveElement? = element
        var guardCount = 0
        while let node = current, guardCount <= TypingTarget.maxClickDepth {
            if chain.contains(where: { AXElementIdentity.equal($0, node) }) { break }
            chain.append(node)
            current = live.parent(of: node)
            guardCount += 1
        }
        clicked.record(pid: pid, element: element, field: nil, chain: chain)
    }

    func recordCoordinateClick(pid: pid_t, point: CGPoint) {
        do {
            guard let hit = try live.elementAtPosition(pid: pid, point: point) else {
                clicked.record(pid: pid, element: nil, chain: [])
                return
            }
            guard !hit.isSecure else {
                clicked.record(pid: pid, element: nil, chain: [])
                return
            }
            var chain: [AXLiveElement] = []
            var current: AXLiveElement? = hit
            var guardCount = 0
            while let node = current, guardCount <= TypingTarget.maxClickDepth {
                if node.isSecure || chain.contains(where: { AXElementIdentity.equal($0, node) }) {
                    break
                }
                chain.append(node)
                current = live.parent(of: node)
                guardCount += 1
            }
            clicked.record(pid: pid, element: hit, field: nil, chain: chain)
        } catch AXLiveError.permission {
            clicked.record(pid: pid, element: nil, chain: [])
        } catch {
            clicked.record(pid: pid, element: nil, chain: [])
        }
    }

}
