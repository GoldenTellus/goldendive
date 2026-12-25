import CoreGraphics
import Foundation

extension AXLiveOps {
    public func handleElement(id: UInt64, fields: [String: Any], accessibility: Bool) -> Reply {
        do {
            guard let rawApp = fields["app"] as? String,
                  !rawApp.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw HelperOpError.invalidArgs("element requires a non-empty string 'app'")
            }
            if fields["want"] != nil {
                let want = try AXLiveOps.parseWant(fields["want"])
                guard accessibility else {
                    throw HelperOpError.permission("accessibility permission is not granted")
                }
                let app = try HelperOpError.resolveApp(
                    rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
                )
                return try elementByWant(id: id, app: app, want: want)
            }
            let parsed = try AXLiveOps.parseIndexFields(fields, requireTarget: true)
            guard accessibility else {
                throw HelperOpError.permission("accessibility permission is not granted")
            }
            let app = try HelperOpError.resolveApp(
                rawApp.trimmingCharacters(in: .whitespacesAndNewlines), using: apps
            )
            let target = try resolveTarget(pid: app.pid, parsed: parsed)
            guard let frame = target.element.frame else {
                throw HelperOpError.notFound("element \(target.index) has no position/size")
            }
            let label = AXLiveOps.label(of: target.element)
            var payload: [String: Any] = [
                "x": Double(frame.x + frame.width / 2),
                "y": Double(frame.y + frame.height / 2),
                "label": label,
                "role": target.element.humanizedRole,
                "n": target.index,
                "capture_id": target.captureID,
                "table": target.table,
                "app": app.name,
                "pid": Int(app.pid)
            ]
            if !target.element.role.isEmpty {
                payload["raw_role"] = target.element.role
            }
            return Reply.success(id: id, payload: payload)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    func elementByWant(
        id: UInt64, app: AppInfo, want: (id: String?, text: String?)
    ) throws -> Reply {
        let elements = try live.elements(pid: app.pid, limits: AXTreeLimits())
        var best: (score: Int, index: Int, element: AXLiveElement, frame: AXFrame)?
        for (offset, element) in elements.enumerated() {
            guard !element.isSecure, let frame = element.frame else { continue }
            let score = AXLiveOps.score(element, wantID: want.id, wantText: want.text)
            guard score > 0 else { continue }
            if best == nil || score > best!.score {
                best = (score, offset + 1, element, frame)
            }
            if score == 3 { break }
        }
        guard let hit = best else {
            throw HelperOpError.notFound("element not found matching want")
        }
        return Reply.success(id: id, payload: [
            "x": Double(hit.frame.x + hit.frame.width / 2),
            "y": Double(hit.frame.y + hit.frame.height / 2),
            "label": AXLiveOps.label(of: hit.element),
            "role": hit.element.humanizedRole,
            "n": hit.index,
            "app": app.name,
            "pid": Int(app.pid)
        ])
    }

    static func score(_ element: AXLiveElement, wantID: String?, wantText: String?) -> Int {
        let id = element.identifier
        let label = element.label.isEmpty ? element.title : element.label
        let title = element.title
        if let wantID, !wantID.isEmpty, id == wantID { return 3 }
        if let wantText, !wantText.isEmpty {
            if label == wantText || title == wantText { return 2 }
            if label.hasPrefix(wantText) || title.hasPrefix(wantText) { return 1 }
        }
        return 0
    }

    static func label(of element: AXLiveElement) -> String {
        for value in [element.label, element.title, element.identifier]
            where !value.isEmpty {
            return value
        }
        return ""
    }
}
