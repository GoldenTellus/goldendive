import CoreGraphics
import Foundation

extension InputService {
    public func handleKey(id: UInt64, fields: [String: Any], accessibility: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("app is required and must be a non-empty string")
            }
            guard let keyString = fields["key"] as? String,
                  !keyString.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("key requires non-empty string key")
            }
            let repeatCount: Int
            if let rawRepeat = fields["repeat"] {
                guard let value = JSONSupport.int(rawRepeat), value >= 1, value <= 200 else {
                    throw HelperOpError.invalidArgs("repeat must be an integer between 1 and 200")
                }
                repeatCount = value
            } else {
                repeatCount = 1
            }
            let chord: KeyChord
            do {
                chord = try KeyMapping.parse(keyString)
            } catch KeySpecError.empty {
                throw HelperOpError.invalidArgs("key requires non-empty string key")
            } catch KeySpecError.unknownModifier(let modifier) {
                throw HelperOpError.invalidArgs(
                    "unknown modifier: \(HelperText.sanitize(modifier, limit: 32))"
                )
            } catch KeySpecError.unknownKey(let token) {
                throw HelperOpError.invalidArgs(
                    "unknown key: \(HelperText.sanitize(token, limit: 32))"
                )
            }
            let route = try InputRequest.route(fields)
            _ = try prepareInput(accessibility: accessibility)
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            let focus = try live.focusedElement(pid: app.pid)
            if focus?.isSecure == true {
                throw HelperOpError.denied(
                    "refusing to send keys while a secure input field has focus"
                )
            }
            let window = windows.mainWindow(pid: app.pid, appHint: app.name)
            let context = try makeContext(app: app, window: window, route: route)
            let stroke = InputKeyStroke(
                keyCode: chord.keyCode, flagsRaw: chord.flagsRaw,
                unicode: [], characters: chord.characters
            )
            let previousFront = backend.frontmostPID()
            let before = backend.windowSnapshot(pid: app.pid)
            for index in 0..<repeatCount {
                if index > 0 { backend.pause(milliseconds: 10) }
                guard backend.postKeys([stroke], context: context) else {
                    throw HelperOpError.failed("failed to post a key event")
                }
            }
            var payload: [String: Any] = [
                "app": app.name, "pid": Int(app.pid), "key": keyString,
                "pressed": repeatCount, "route": route.rawValue,
                "via": route == .foreground ? "hid-events" : "pid-events",
                "effect": "unverifiable"
            ]
            if route == .background {
                let hasCommand = (chord.flagsRaw & CGEventFlags.maskCommand.rawValue) != 0
                payload.merge(focusGuard(
                    previousFront: previousFront, targetPID: app.pid,
                    before: before, waitMs: hasCommand ? 300 : 30
                )) { _, new in new }
            }
            if let window { payload["window"] = Int(window.id) }
            return Reply.success(id: id, payload: payload)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }
}
