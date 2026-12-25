import CoreGraphics
import Foundation

extension InputService {
    public func handleScroll(id: UInt64, fields: [String: Any], accessibility: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("app is required and must be a non-empty string")
            }
            let target = try parseScrollTarget(fields)
            let direction: String
            if let rawDirection = fields["direction"] {
                guard let string = rawDirection as? String,
                      let normalized = ScrollPlan.normDirection(string) else {
                    throw HelperOpError.invalidArgs("direction must be up, down, left or right")
                }
                direction = normalized
            } else {
                direction = "down"
            }
            let pages: Double
            if let rawPages = fields["pages"] {
                guard let value = JSONSupport.positiveDouble(rawPages) else {
                    throw HelperOpError.invalidArgs("pages must be a positive number")
                }
                pages = min(max(value, 0.1), 10.0)
            } else {
                pages = 1.0
            }
            let route = try InputRequest.route(fields)
            _ = try prepareInput(accessibility: accessibility)
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            switch target {
            case .element(let rawTarget):
                var targetFields = fields
                if fields["target"] == nil { targetFields["target"] = rawTarget }
                let resolved = try axOps.resolveTarget(pid: app.pid, fields: targetFields)
                if let payload = try scrollElement(
                    app: app, resolved: resolved, direction: direction,
                    pages: pages, route: route, fields: fields
                ) {
                    return Reply.success(id: id, payload: payload)
                }
            case .point(let point):
                let resolved = try InputRequest.resolveGlobalPoint(
                    point, app: app, fields: fields, windows: windows
                )
                let context = try makeContext(
                    app: app, window: resolved.window, route: route
                )
                let ticks = ScrollPlan.ticks(direction: direction, pages: pages)
                for (index, tick) in ticks.enumerated() {
                    guard backend.postScroll(tick, at: resolved.point, context: context) else {
                        throw HelperOpError.failed("failed to post a scroll event")
                    }
                    if index + 1 < ticks.count {
                        backend.pause(milliseconds: ScrollPlan.tickDelayMs)
                    }
                }
                var payload: [String: Any] = [
                    "app": app.name, "pid": Int(app.pid),
                    "direction": direction, "pages": pagesValue(pages),
                    "ticks": ticks.count,
                    "x": Double(resolved.point.x), "y": Double(resolved.point.y),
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
            throw HelperOpError.failed("scroll could not be delivered")
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    enum ScrollTarget {
        case element(Any)
        case point(CGPoint)
    }

    func parseScrollTarget(_ fields: [String: Any]) throws -> ScrollTarget {
        if let raw = fields["target"] {
            if let index = JSONSupport.int(raw), index >= 1 { return .element(index) }
            if let token = raw as? String, AXCaptureToken.parse(token) != nil {
                return .element(token)
            }
            if let point = JSONSupport.point(raw) { return .point(point) }
            throw HelperOpError.invalidArgs("scroll target must be an element index or [x, y]")
        }
        if let rawIndex = fields["index"] {
            guard let index = JSONSupport.int(rawIndex), index >= 1 else {
                throw HelperOpError.invalidArgs("scroll target must be an element index or [x, y]")
            }
            return .element(index)
        }
        if let x = JSONSupport.double(fields["x"]), let y = JSONSupport.double(fields["y"]) {
            return .point(CGPoint(x: x, y: y))
        }
        throw HelperOpError.invalidArgs("scroll requires target index or [x, y]")
    }

    func pagesValue(_ pages: Double) -> Any {
        if pages == pages.rounded() { return Int(pages) }
        return pages
    }

    func scrollActions(for direction: String) -> [String] {
        switch direction {
        case "up": return ["AXScrollUpByPage", "AXDecrement"]
        case "down": return ["AXScrollDownByPage", "AXIncrement"]
        case "left": return ["AXScrollLeftByPage", "AXDecrement"]
        default: return ["AXScrollRightByPage", "AXIncrement"]
        }
    }

    func scrollElement(
        app: AppInfo, resolved: AXResolvedTarget, direction: String,
        pages: Double, route: InputRoute, fields: [String: Any]
    ) throws -> [String: Any]? {
        let wanted = scrollActions(for: direction)
        let steps = max(1, Int(pages.rounded()))
        var node: AXLiveElement? = resolved.element
        var visited = Set<String>()
        for _ in 0..<8 {
            guard let current = node else { break }
            let key = "\(current.role)#\(current.identifier)#\(current.title)#\(current.frame?.x ?? 0)"
            guard visited.insert(key).inserted else { break }
            let actions = live.actions(of: current)
            if let action = wanted.first(where: { actions.contains($0) }) {
                var succeeded = false
                for _ in 0..<steps {
                    do {
                        if try live.perform(action: action, on: current) {
                            succeeded = true
                        }
                    } catch AXLiveError.permission {
                        throw HelperOpError.permission("accessibility permission is not granted")
                    }
                }
                if succeeded {
                    return [
                        "app": app.name, "pid": Int(app.pid), "n": resolved.index,
                        "capture_id": resolved.captureID, "table": resolved.table,
                        "direction": direction, "pages": pagesValue(pages),
                        "action": action, "via": "ax-scroll", "effect": "unverifiable"
                    ]
                }
            }
            node = live.parent(of: current)
        }
        guard let frame = resolved.element.frame else {
            throw HelperOpError.notFound("element \(resolved.index) has no position/size")
        }
        let center = CGPoint(x: frame.x + frame.width / 2, y: frame.y + frame.height / 2)
        let window = InputRequest.window(
            containing: center, app: app, fields: fields, windows: windows
        )
        let context = try makeContext(app: app, window: window, route: route)
        let ticks = ScrollPlan.ticks(direction: direction, pages: pages)
        for (index, tick) in ticks.enumerated() {
            guard backend.postScroll(tick, at: center, context: context) else {
                throw HelperOpError.failed("failed to post a scroll event")
            }
            if index + 1 < ticks.count { backend.pause(milliseconds: ScrollPlan.tickDelayMs) }
        }
        var payload: [String: Any] = [
            "app": app.name, "pid": Int(app.pid), "n": resolved.index,
            "capture_id": resolved.captureID, "table": resolved.table,
            "x": Double(center.x), "y": Double(center.y),
            "direction": direction, "pages": pagesValue(pages), "ticks": ticks.count,
            "route": route.rawValue,
            "via": route == .foreground ? "hid-events" : "pid-events",
            "effect": "unverifiable"
        ]
        if let window { payload["window"] = Int(window.id) }
        return payload
    }
}
