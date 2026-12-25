import Foundation

extension AXQueryService {
    /// `open_folder`: binds a directory row token + gesture, revalidates the
    /// directory fingerprint against a fresh backend snapshot (fail-closed),
    /// consumes the capture tokens so nothing can replay, and performs at most
    /// one native action. Local ordinary folders use the native AX menu path
    /// without activation; cloud/Drive rows may activate the app but must
    /// re-check frontmost before acting. Unknown results are observe-only.
    public mutating func handleOpenFolder(
        id: UInt64, fields: [String: Any], accessibility: Bool
    ) -> Reply {
        do {
            guard accessibility else {
                throw HelperOpError.permission("accessibility permission is not granted")
            }
            let gesture = try AXDirectoryGesture.parse(fields["gesture"])
            let route = try AXDirectoryActionOps.parseRoute(fields)
            let token = try AXDirectoryActionOps.parseToken(fields)
            let binding = try directoryState.lookup(token)
            let selectedRow = try AXDirectoryActionOps.resolveBoundRow(
                binding, fields: fields
            )
            let fresh = try revalidate(binding: binding, selectedRow: selectedRow)
            guard fresh.row.kind == "folder" else {
                throw HelperOpError.invalidArgs("open_folder requires a folder row")
            }
            guard let rowPath = fresh.row.path else {
                throw HelperOpError.denied("folder_path_unverified: row has no path")
            }
            let rowScope = localPathProbe.inspect(rowPath).scope
            if binding.scope == .local || binding.token.hasPrefix("dir_local-") {
                guard binding.scope == .local, binding.token.hasPrefix("dir_local-"),
                      fresh.local, rowScope == .local else {
                    throw HelperOpError.stale(
                        "local directory changed; re-query ax.directory.local"
                    )
                }
            }
            switch rowScope {
            case .local, .icloud, .cloud, .drive, .network:
                break
            case .missing, .invalid:
                throw HelperOpError.denied(
                    "folder_path_unverified: \(rowScope.rawValue) path"
                )
            }
            // Consume every token bound to this capture before acting: a second
            // call with the same row/capture token is refused (no replay).
            directoryState.consumeCapture(binding.captureID)
            let rawRow = AXDirectoryRawRow(
                name: fresh.row.name, kind: fresh.row.kind,
                path: fresh.row.path, frame: fresh.row.frame
            )
            var payload: [String: Any] = [
                "app": binding.app,
                "pid": Int(binding.pid),
                "window_title": AXText.clean(binding.windowTitle, limit: 200),
                "scope": binding.scope.rawValue,
                "gesture": gesture.rawValue,
                "route": route,
                "row": [
                    "n": fresh.row.n,
                    "name": fresh.row.name,
                    "kind": fresh.row.kind,
                    "path": AXText.clean(rowPath, limit: 400)
                ],
                "path": AXText.clean(rowPath, limit: 400),
                "path_scope": rowScope.rawValue,
                "capture_id": binding.captureID,
                "table": binding.table,
                "effect": "unverifiable",
                "observed": true,
                "replay": false,
                "token_consumed": true
            ]
            if let windowID = binding.windowID { payload["window_id"] = Int(windowID) }
            if rowScope == .local {
                let opened = try directoryBackend.openFolder(
                    row: rawRow, gesture: gesture, pid: binding.pid
                )
                payload["opened"] = opened
                payload["directory_status"] = opened ? "opened" : "pending"
                payload["via"] = "ax-menu"
            } else {
                guard try directoryBackend.activateApp(pid: binding.pid) else {
                    throw HelperOpError.failed("could not activate app for cloud folder")
                }
                guard waitForFrontmost(pid: binding.pid) else {
                    throw HelperOpError.needsFocus(
                        "folder target is not frontmost after activation"
                    )
                }
                let opened = try directoryBackend.openFolder(
                    row: rawRow, gesture: gesture, pid: binding.pid
                )
                payload["activated"] = true
                payload["frontmost"] = true
                payload["opened"] = opened
                payload["directory_status"] = opened ? "opened" : "pending"
                payload["via"] = "app-activate+ax-menu"
            }
            return Reply.success(id: id, payload: payload)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }
}
