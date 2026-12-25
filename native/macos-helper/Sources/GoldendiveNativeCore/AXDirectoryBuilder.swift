import Foundation

public enum AXDirectoryBuilder {
    public static func validate(
        window: AXDirectoryWindowSnapshot,
        scope: AXDirectoryScope,
        probe: AXLocalPathProbing
    ) throws -> AXValidatedDirectory {
        let dirPath: String?
        if let rawPath = window.path {
            dirPath = try AXLocalPath.validate(rawPath)
        } else {
            dirPath = nil
        }
        var pathScope: AXDirectoryPathScope = .invalid
        if scope == .local {
            guard let dirPath else {
                throw HelperOpError.denied("directory_not_local: Finder directory has no local path")
            }
            let info = probe.inspect(dirPath)
            pathScope = info.scope
            switch info.scope {
            case .local:
                guard info.exists else {
                    throw HelperOpError.notFound("directory not found")
                }
                guard info.isDirectory else {
                    throw HelperOpError.invalidArgs("directory path is not a directory")
                }
            case .icloud, .cloud, .network, .drive:
                throw HelperOpError.denied(
                    "directory_not_local: \(info.scope.rawValue) directories are not local"
                )
            case .invalid:
                throw HelperOpError.invalidArgs("directory path is not a local directory")
            case .missing:
                throw HelperOpError.notFound("directory not found")
            }
        } else if let dirPath {
            pathScope = probe.inspect(dirPath).scope
        }

        var rows: [AXDirectoryRowSnapshot] = []
        var truncated = window.truncated
        let rowCap = AXTreeLimits().maxChildrenPerList
        if window.rows.count > rowCap { truncated = true }
        for raw in window.rows.prefix(rowCap) {
            if raw.secure { continue }
            let name = try AXLocalPath.validateName(raw.name)
            let kind = normalizedKind(raw.kind)
            var rowPath: String?
            if let rawPath = raw.path {
                let normalized = try AXLocalPath.validate(rawPath)
                if let dirPath {
                    rowPath = try AXLocalPath.validateContained(
                        directory: dirPath, name: name, rowPath: normalized
                    )
                } else {
                    rowPath = normalized
                }
            } else if let dirPath {
                rowPath = AXLocalPath.join(directory: dirPath, name: name)
            }
            if scope == .local {
                guard let rowPath else {
                    truncated = true
                    continue
                }
                let info = probe.inspect(rowPath)
                guard info.scope == .local, info.exists else {
                    truncated = true
                    continue
                }
                if kind == "folder" && !info.isDirectory {
                    truncated = true
                    continue
                }
                if kind == "file" && !info.isFile {
                    truncated = true
                    continue
                }
                if kind == "other" && !info.isDirectory && !info.isFile {
                    truncated = true
                    continue
                }
            }
            rows.append(AXDirectoryRowSnapshot(
                n: rows.count + 1, name: name, kind: kind, path: rowPath, frame: raw.frame
            ))
        }
        return AXValidatedDirectory(
            window: window, path: dirPath, pathScope: pathScope,
            rows: rows, truncated: truncated
        )
    }

    public static func fingerprint(_ directory: AXValidatedDirectory) -> String {
        var parts = [directory.window.title, directory.path ?? ""]
        for row in directory.rows {
            parts.append("\(row.name)|\(row.kind)|\(row.path ?? "")")
        }
        return FNV1a.hex(Data(parts.joined(separator: "\n").utf8))
    }

    public static func normalizedKind(_ raw: String) -> String {
        switch raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "folder", "directory", "dir": return "folder"
        case "file", "regular": return "file"
        default: return "other"
        }
    }

    public static func rowBinding(_ row: AXDirectoryRowSnapshot) -> AXDirectoryRowBinding {
        AXDirectoryRowBinding(n: row.n, name: row.name, kind: row.kind, path: row.path)
    }
}
