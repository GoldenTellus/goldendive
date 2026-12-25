import Foundation

extension AXQueryService {
    struct FreshRow {
        let row: AXDirectoryRowSnapshot
        let local: Bool
    }

    mutating func revalidate(
        binding: AXDirectoryBinding, selectedRow: AXDirectoryRowBinding
    ) throws -> FreshRow {
        let windows: [AXDirectoryWindowSnapshot]
        do {
            windows = try directoryBackend.windows(pid: binding.pid, app: binding.app)
        } catch {
            throw HelperOpError.stale("directory is no longer readable; re-query ax.directory")
        }
        guard let freshWindow = AXDirectoryActionOps.findFreshWindow(
            windows, binding: binding
        ) else {
            throw HelperOpError.stale("directory window changed; re-query ax.directory")
        }
        let validated: AXValidatedDirectory
        do {
            validated = try AXDirectoryBuilder.validate(
                window: freshWindow, scope: binding.scope, probe: localPathProbe
            )
        } catch {
            throw HelperOpError.stale("directory changed since capture; re-query ax.directory")
        }
        guard validated.path == binding.directoryPath,
              AXDirectoryBuilder.fingerprint(validated) == binding.fingerprint else {
            throw HelperOpError.stale("directory changed since capture; re-query ax.directory")
        }
        guard let row = validated.rows.first(where: { candidate in
            candidate.name == selectedRow.name && candidate.kind == selectedRow.kind
                && candidate.path == selectedRow.path
        }) else {
            throw HelperOpError.stale("directory row changed; re-query ax.directory")
        }
        var local = validated.pathScope == .local
        if let path = row.path {
            local = local && localPathProbe.inspect(path).scope == .local
        }
        return FreshRow(row: row, local: local)
    }

    func waitForFrontmost(pid: pid_t) -> Bool {
        let polls = 5
        for attempt in 0..<polls {
            if directoryBackend.frontmostPID() == pid { return true }
            if attempt < polls - 1 { directoryBackend.pause(milliseconds: 40) }
        }
        return false
    }
}

public enum AXDirectoryActionOps {
    public static func parseToken(_ fields: [String: Any]) throws -> String {
        var token: String?
        for key in ["token", "directory_token"] {
            guard let raw = fields[key], !(raw is NSNull) else { continue }
            guard let value = raw as? String, !value.isEmpty else {
                throw HelperOpError.invalidArgs("\(key) must be a non-empty string")
            }
            if let existing = token, existing != value {
                throw HelperOpError.invalidArgs("token fields disagree")
            }
            token = value
        }
        guard let token else {
            throw HelperOpError.invalidArgs("open_folder requires a directory row token")
        }
        return token
    }

    public static func parseRoute(_ fields: [String: Any]) throws -> String {
        let raw = fields["route"] ?? fields["mode"]
        guard let raw, !(raw is NSNull) else { return "background" }
        guard let value = raw as? String else {
            throw HelperOpError.invalidArgs("route must be a string")
        }
        let normalized = value.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard normalized == "background" || normalized == "drive" else {
            throw HelperOpError.invalidArgs("route must be background or drive")
        }
        return normalized
    }

    public static func resolveBoundRow(
        _ binding: AXDirectoryBinding, fields: [String: Any]
    ) throws -> AXDirectoryRowBinding {
        var ordinal: Int?
        if let raw = fields["row"], !(raw is NSNull) {
            guard let value = JSONSupport.int(raw), value >= 1 else {
                throw HelperOpError.invalidArgs("row must be a positive integer")
            }
            ordinal = value
        }
        var name: String?
        if let raw = fields["name"], !(raw is NSNull) {
            guard let value = raw as? String else {
                throw HelperOpError.invalidArgs("name must be a string")
            }
            name = try AXLocalPath.validateName(value)
        }
        if let bound = binding.row {
            if let ordinal, ordinal != bound.n {
                throw HelperOpError.invalidArgs("row does not match the token")
            }
            if let name, name != bound.name {
                throw HelperOpError.invalidArgs("name does not match the token")
            }
            return bound
        }
        if let ordinal {
            guard let row = binding.rows.first(where: { $0.n == ordinal }) else {
                throw HelperOpError.notFound("directory row not found in capture")
            }
            if let name, name != row.name {
                throw HelperOpError.invalidArgs("row and name disagree")
            }
            return row
        }
        if let name {
            let matches = binding.rows.filter {
                $0.name.lowercased() == name.lowercased()
            }
            guard matches.count == 1, let row = matches.first else {
                throw HelperOpError.notFound("directory row not found in capture")
            }
            return row
        }
        throw HelperOpError.invalidArgs(
            "open_folder requires a row token, or a directory token with row or name"
        )
    }

    public static func findFreshWindow(
        _ windows: [AXDirectoryWindowSnapshot], binding: AXDirectoryBinding
    ) -> AXDirectoryWindowSnapshot? {
        if let id = binding.windowID {
            if let match = windows.first(where: { $0.id == id }) { return match }
        }
        if let match = windows.first(where: {
            $0.title == binding.windowTitle && $0.path == binding.directoryPath
        }) {
            return match
        }
        if binding.directoryPath == nil,
           let match = windows.first(where: { $0.title == binding.windowTitle }) {
            return match
        }
        return nil
    }
}
