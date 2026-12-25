import Foundation

extension AXQueryService {
    /// `ax.directory` / `ax.directory.local` / `ax.directory.window`.
    /// Returns bounded directory rows for a Finder window/folder with
    /// `dir_<UUID>` (or `dir_local-<UUID>` for local) tokens bound to the
    /// current directory fingerprint + capture. Secure rows are never listed.
    public mutating func handleDirectory(
        id: UInt64,
        scope: AXDirectoryScope,
        fields: [String: Any],
        accessibility: Bool
    ) -> Reply {
        do {
            guard accessibility else {
                throw HelperOpError.permission("accessibility permission is not granted")
            }
            let resolved = try resolveDirectoryApp(fields: fields)
            if scope == .local, !AXDirectoryOps.isFinder(resolved) {
                throw HelperOpError.denied(
                    "directory_local_requires_finder: only Finder local directories are supported"
                )
            }
            let selector = try AXDirectoryWindowSelector.parse(fields)
            let names = try AXDirectoryFilter.parseNames(fields)
            let side: AXDirectorySide?
            if scope == .window {
                side = try AXDirectorySide.parse(fields["direction"])
            } else {
                if fields["direction"] != nil, !(fields["direction"] is NSNull) {
                    throw HelperOpError.invalidArgs(
                        "direction is only supported by ax.directory.window"
                    )
                }
                side = nil
            }
            let limit = try AXDirectoryFilter.parseLimit(fields)
            let windows = try directoryBackend.windows(pid: resolved.pid, app: resolved.name)
            let window = try AXDirectoryOps.selectWindow(windows, selector: selector)
            let validated = try AXDirectoryBuilder.validate(
                window: window, scope: scope, probe: localPathProbe
            )
            let fingerprint = AXDirectoryBuilder.fingerprint(validated)
            let filtered = AXDirectoryFilter.apply(
                rows: validated.rows, names: names, side: side,
                windowFrame: validated.window.frame, limit: limit
            )
            let (captureID, table) = directoryState.nextCapture()
            let rowBindings = validated.rows.map { AXDirectoryBuilder.rowBinding($0) }
            let dirToken = directoryState.makeToken(scope: scope)
            directoryState.store(
                token: dirToken, captureID: captureID, table: table, scope: scope,
                app: resolved.name, pid: resolved.pid, windowID: validated.window.id,
                windowTitle: validated.window.title, directoryPath: validated.path,
                fingerprint: fingerprint, row: nil, rows: rowBindings
            )
            var rowsJSON: [[String: Any]] = []
            for row in filtered.rows {
                let rowToken = directoryState.makeToken(scope: scope)
                directoryState.store(
                    token: rowToken, captureID: captureID, table: table, scope: scope,
                    app: resolved.name, pid: resolved.pid, windowID: validated.window.id,
                    windowTitle: validated.window.title, directoryPath: validated.path,
                    fingerprint: fingerprint, row: AXDirectoryBuilder.rowBinding(row),
                    rows: rowBindings
                )
                rowsJSON.append(row.jsonObject(token: rowToken))
            }
            var payload: [String: Any] = [
                "scope": scope.rawValue,
                "app": AXText.clean(resolved.name, limit: 120),
                "pid": Int(resolved.pid),
                "window_title": AXText.clean(validated.window.title, limit: 200),
                "rows": rowsJSON,
                "count": rowsJSON.count,
                "total": validated.rows.count,
                "truncated": validated.truncated || filtered.truncated,
                "capture_id": captureID,
                "table": table,
                "directory_token": dirToken,
                "token_ttl_ms": directoryState.tokenTTLMs(),
                "path_scope": validated.pathScope.rawValue,
                "local_only": scope == .local
            ]
            if let windowID = validated.window.id { payload["window_id"] = Int(windowID) }
            if let path = validated.path {
                payload["path"] = AXText.clean(path, limit: 400)
            }
            if let bundleID = resolved.bundleID {
                payload["bundle_id"] = AXText.clean(bundleID, limit: 120)
            }
            if let side { payload["direction"] = side.rawValue }
            if let names { payload["names"] = names }
            return Reply.success(id: id, payload: payload)
        } catch {
            return AXLiveOps.mapError(error).reply(id: id)
        }
    }

    private func resolveDirectoryApp(fields: [String: Any]) throws -> AXResolvedApp {
        let rawApp: String
        if let raw = fields["app"], !(raw is NSNull) {
            guard let string = raw as? String else {
                throw HelperOpError.invalidArgs("app must be a non-empty string")
            }
            rawApp = string
        } else {
            rawApp = "Finder"
        }
        let query = rawApp.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else {
            throw HelperOpError.invalidArgs("app must be a non-empty string")
        }
        switch resolver.resolve(query: query) {
        case .found(let app):
            return app
        case .notFound:
            throw HelperOpError.notFound(
                "application not found or not running: \(HelperText.sanitize(query, limit: 80))"
            )
        case .ambiguous(let count):
            throw HelperOpError.ambiguous(query, count)
        }
    }
}

public enum AXDirectoryOps {
    public static func isFinder(_ app: AXResolvedApp) -> Bool {
        if app.bundleID?.lowercased() == "com.apple.finder" { return true }
        return app.name.lowercased() == "finder"
    }

    public static func selectWindow(
        _ windows: [AXDirectoryWindowSnapshot],
        selector: AXDirectoryWindowSelector
    ) throws -> AXDirectoryWindowSnapshot {
        guard !windows.isEmpty else {
            throw HelperOpError.notFound("no directory window found")
        }
        var candidates = windows
        if let id = selector.id {
            candidates = candidates.filter { $0.id == id }
        }
        if let title = selector.title {
            candidates = candidates.filter { $0.title == title }
        }
        guard let first = candidates.first else {
            throw HelperOpError.notFound("directory window not found")
        }
        return first
    }
}
