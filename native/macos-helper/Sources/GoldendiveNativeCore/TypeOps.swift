import ApplicationServices
import CoreGraphics
import Foundation

struct TypingResolution {
    let facts: TypingTargetFacts
    let target: AXLiveElement?
    let focusSecure: Bool
    let ambiguous: Bool
    let fields: Int
    let focusedRole: String
}

extension InputService {
    public func handleTypeTarget(id: UInt64, fields: [String: Any], accessibility: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("typetarget requires a non-empty string 'app'")
            }
            guard accessibility else {
                throw HelperOpError.permission("accessibility permission is not granted")
            }
            try HelperOpError.checkSession(session)
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            let title = windows.mainWindow(pid: app.pid, appHint: app.name)?.title ?? ""
            let resolution = try resolveTyping(pid: app.pid, appName: app.name, windowTitle: title)
            let report = TypingTargetReportBuilder.build(resolution.facts)
            var payload = report.jsonObject()
            payload["app"] = app.name
            payload["pid"] = Int(app.pid)
            payload["refused"] = report.refusal != nil
            return Reply.success(id: id, payload: payload)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    public func handleType(id: UInt64, fields: [String: Any], accessibility: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("app is required and must be a non-empty string")
            }
            guard let text = fields["text"] as? String else {
                throw HelperOpError.invalidArgs("type requires string text")
            }
            let route = try InputRequest.route(fields)
            _ = try prepareInput(accessibility: accessibility)
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            if text.isEmpty {
                return Reply.success(id: id, payload: [
                    "app": app.name, "pid": Int(app.pid), "typed": true,
                    "chars": 0, "via": "none", "effect": "confirmed", "verified": true
                ])
            }
            let title = windows.mainWindow(pid: app.pid, appHint: app.name)?.title ?? ""
            let resolution = try resolveTyping(pid: app.pid, appName: app.name, windowTitle: title)
            if resolution.focusSecure {
                throw HelperOpError.denied(
                    TypingTarget.secureRefusal(role: resolution.focusedRole)
                )
            }
            if resolution.ambiguous {
                throw HelperOpError.invalidArgs(
                    TypingTarget.refusal(
                        app: app.name, fields: resolution.fields,
                        focusedRole: resolution.focusedRole
                    )
                )
            }
            if let target = resolution.target {
                guard !target.isSecure else {
                    throw HelperOpError.denied(TypingTarget.secureRefusal(role: target.role))
                }
                if let inserted = insertViaAX(target: target, text: text) {
                    var payload: [String: Any] = [
                        "app": app.name, "pid": Int(app.pid), "typed": true,
                        "chars": text.count, "via": inserted.via,
                        "verified": inserted.verified, "effect": inserted.effect,
                        "route": "ax"
                    ]
                    if !target.role.isEmpty { payload["target_role"] = target.role }
                    return Reply.success(id: id, payload: payload)
                }
            }
            return try postTextEvents(
                id: id, app: app, text: text, route: route
            )
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    func resolveTyping(
        pid: pid_t, appName: String, windowTitle: String
    ) throws -> TypingResolution {
        let focused = try live.focusedElement(pid: pid)
        let focusSecure = focused?.isSecure ?? false
        let focusedRole = focused?.role ?? ""
        let focusedEditable: AXLiveElement? = {
            guard let focused, !focusSecure, isEditable(focused, allowUnsettable: true) else {
                return nil
            }
            return focused
        }()
        let clickedField: AXLiveElement? = {
            guard let field = clicked.clickedField(pid: pid), !field.isSecure,
                  isEditable(field, allowUnsettable: true) else { return nil }
            return field
        }()
        let elements = try live.elements(pid: pid, limits: AXTreeLimits())
        let editableFields = elements.filter {
            !$0.isSecure && AXRole.isEditable($0.role, subrole: $0.subrole)
        }
        let fieldsCount = editableFields.count
        var clickedFocus = false
        if clickedField == nil, focusedEditable == nil, !focusSecure, let focused {
            if let depth = clicked.depth(of: focused, pid: pid) {
                clickedFocus = TypingTarget.clickPutFocus(
                    focusedRole: focusedRole, depth: depth
                )
            }
        }
        let source = TypingTarget.pick(
            clicked: clickedField != nil, focused: focusedEditable != nil,
            fields: fieldsCount, clickedFocus: clickedFocus
        )
        let ambiguous = TypingTarget.ambiguous(
            clicked: clickedField != nil, focused: focusedEditable != nil,
            fields: fieldsCount, clickedFocus: clickedFocus
        )
        let target: AXLiveElement?
        switch source {
        case .clicked: target = clickedField
        case .focused: target = focusedEditable
        case .only: target = editableFields.first
        case .clickedFocus, .none: target = nil
        }
        let safeTarget = (target?.isSecure ?? false) ? nil : target
        let label = safeTarget.map { elementLabel($0) } ?? ""
        let multiline = safeTarget.map { isMultiline($0) } ?? false
        let facts = TypingTargetFacts(
            foundTarget: safeTarget != nil,
            fields: fieldsCount,
            focusedRole: focusedRole,
            focusSecure: focusSecure,
            targetSecure: target?.isSecure ?? false,
            source: source,
            refusal: nil,
            role: safeTarget?.role ?? "",
            label: label,
            multiline: multiline,
            window: windowTitle,
            appName: appName
        )
        return TypingResolution(
            facts: facts, target: safeTarget, focusSecure: focusSecure,
            ambiguous: ambiguous, fields: fieldsCount, focusedRole: focusedRole
        )
    }

    func isEditable(_ element: AXLiveElement, allowUnsettable: Bool) -> Bool {
        guard !element.isSecure else { return false }
        let role = element.role
        let roleDesc = live.roleDescription(element).lowercased()
        let isTextRole = AXRole.isEditable(role, subrole: element.subrole) || roleDesc == "editor"
        guard isTextRole else { return false }
        if live.isSettable(element, attribute: kAXSelectedTextAttribute) { return true }
        if live.isSettable(element, attribute: kAXValueAttribute) { return true }
        return allowUnsettable && (role == "AXTextArea" || roleDesc == "editor")
    }

    func elementLabel(_ element: AXLiveElement) -> String {
        guard !element.isSecure else { return "" }
        let raw = [element.label, element.placeholder, element.title, element.help]
            .first { !$0.isEmpty } ?? ""
        return AXText.clean(raw, limit: 200)
    }

    func isMultiline(_ element: AXLiveElement) -> Bool {
        element.role == "AXTextArea" || live.roleDescription(element).lowercased() == "editor"
    }

    struct AXInsertResult {
        let via: String
        let verified: Bool
        let effect: String
    }

    func insertViaAX(target: AXLiveElement, text: String) -> AXInsertResult? {
        guard !target.isSecure else { return nil }
        let beforeValue = live.readValue(target)
        let beforeSelected = live.readSelectedText(target)
        if live.setSelectedText(target, text: text) {
            if let afterSelected = live.readSelectedText(target), afterSelected == text {
                return AXInsertResult(via: "ax-insert", verified: true, effect: "confirmed")
            }
            if let beforeValue {
                if waitForValueChange(target, before: beforeValue, timeoutMs: 250) {
                    return AXInsertResult(via: "ax-insert", verified: true, effect: "confirmed")
                }
                return nil
            }
            if beforeSelected == text {
                return AXInsertResult(via: "ax-insert", verified: true, effect: "confirmed")
            }
            return AXInsertResult(via: "ax-insert", verified: false, effect: "unverifiable")
        }
        if let beforeValue, live.isSettable(target, attribute: kAXValueAttribute),
           live.setValue(target, text: beforeValue + text) {
            if waitForValueChange(target, before: beforeValue, timeoutMs: 250) {
                return AXInsertResult(via: "ax-insert", verified: true, effect: "confirmed")
            }
        }
        return nil
    }

    func waitForValueChange(_ element: AXLiveElement, before: String, timeoutMs: Int) -> Bool {
        let deadline = Date().addingTimeInterval(Double(timeoutMs) / 1000.0)
        while true {
            if let value = live.readValue(element), value != before { return true }
            if Date() >= deadline { return false }
            backend.pause(milliseconds: 20)
        }
    }

    func postTextEvents(
        id: UInt64, app: AppInfo, text: String, route: InputRoute
    ) throws -> Reply {
        let strokes = TextPlan.strokes(for: text).map { stroke -> InputKeyStroke in
            let chars = String(decoding: stroke.unicode, as: UTF16.self)
            return InputKeyStroke(
                keyCode: stroke.keyCode, flagsRaw: stroke.flagsRaw,
                unicode: stroke.unicode, characters: chars
            )
        }
        let window = windows.mainWindow(pid: app.pid, appHint: app.name)
        let context = try makeContext(app: app, window: window, route: route)
        let previousFront = backend.frontmostPID()
        let before = backend.windowSnapshot(pid: app.pid)
        guard backend.postKeys(strokes, context: context) else {
            throw HelperOpError.failed("failed to post text key events")
        }
        var payload: [String: Any] = [
            "app": app.name, "pid": Int(app.pid), "typed": true,
            "chars": text.count,
            "via": route == .foreground ? "hid-events" : "pid-events",
            "verified": false, "effect": "unverifiable",
            "route": route.rawValue
        ]
        if route == .background {
            payload.merge(focusGuard(
                previousFront: previousFront, targetPID: app.pid,
                before: before, waitMs: 60
            )) { _, new in new }
        }
        if let window { payload["window"] = Int(window.id) }
        return Reply.success(id: id, payload: payload)
    }
}
