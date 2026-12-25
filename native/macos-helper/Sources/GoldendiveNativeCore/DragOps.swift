import CoreGraphics
import Foundation

extension InputService {
    public func handleDrag(id: UInt64, fields: [String: Any], accessibility: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("app is required and must be a non-empty string")
            }
            guard let fromRaw = fields["from"], let toRaw = fields["to"],
                  let from = JSONSupport.point(fromRaw), let to = JSONSupport.point(toRaw) else {
                throw HelperOpError.invalidArgs("drag requires from [x, y] and to [x, y]")
            }
            let flags = try InputRequest.modifiers(fields)
            let route = try InputRequest.route(fields)
            var steps = MousePlan.dragSteps
            if let rawSteps = fields["steps"] {
                guard let value = JSONSupport.int(rawSteps), value >= 2, value <= 64 else {
                    throw HelperOpError.invalidArgs("steps must be an integer between 2 and 64")
                }
                steps = value
            }
            _ = try prepareInput(accessibility: accessibility)
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            let fromResolved = try InputRequest.resolveGlobalPoint(
                from, app: app, fields: fields, windows: windows
            )
            let toResolved = try InputRequest.resolveGlobalPoint(
                to, app: app, fields: fields, windows: windows
            )
            let context = try makeContext(
                app: app, window: fromResolved.window ?? toResolved.window, route: route
            )
            let plan = MousePlan.drag(
                from: fromResolved.point, to: toResolved.point,
                steps: steps, flagsRaw: flags
            )
            try execute(plan, context: context)
            var payload: [String: Any] = [
                "app": app.name, "pid": Int(app.pid),
                "from": [Double(fromResolved.point.x), Double(fromResolved.point.y)],
                "to": [Double(toResolved.point.x), Double(toResolved.point.y)],
                "steps": steps, "route": route.rawValue,
                "via": route == .foreground ? "hid-events" : "pid-events",
                "effect": "unverifiable"
            ]
            if let window = fromResolved.window ?? toResolved.window {
                payload["window"] = Int(window.id)
            }
            return Reply.success(id: id, payload: payload)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

}
