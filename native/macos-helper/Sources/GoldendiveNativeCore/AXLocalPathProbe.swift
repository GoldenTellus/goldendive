import Foundation

/// Classification of a Finder window/folder path for `ax.directory.local`
/// (scope SD-19 / C-02). Only `.local` ordinary directories are accepted.
public enum AXDirectoryPathScope: String, Equatable, Sendable {
    case local
    case icloud
    case cloud
    case network
    case drive
    case missing
    case invalid
}

public struct AXLocalPathInfo: Equatable, Sendable {
    public let scope: AXDirectoryPathScope
    public let exists: Bool
    public let isDirectory: Bool
    public let isFile: Bool

    public init(
        scope: AXDirectoryPathScope, exists: Bool = false,
        isDirectory: Bool = false, isFile: Bool = false
    ) {
        self.scope = scope
        self.exists = exists
        self.isDirectory = isDirectory
        self.isFile = isFile
    }
}

/// Injectable local-path classifier. Tests use a stub; the production probe
/// combines path heuristics (iCloud/CloudStorage/Drive/network) with
/// `FileManager`/`URLResourceValues.volumeIsLocal`.
public protocol AXLocalPathProbing {
    func inspect(_ path: String) -> AXLocalPathInfo
}

public extension AXLocalPathProbing {
    func classify(_ path: String) -> AXDirectoryPathScope { inspect(path).scope }
}

/// Strict absolute-path validation for directory rows/paths: rejects relative
/// paths, control characters, `..`/`.` components, empty components, and
/// oversized input fail-closed.
public enum AXLocalPath {
    public static let maxPathChars = 1024
    public static let maxNameChars = 255

    public static func validate(_ raw: String) throws -> String {
        guard !raw.isEmpty, raw.unicodeScalars.count <= maxPathChars else {
            throw HelperOpError.invalidArgs(
                "directory path must be 1...\(maxPathChars) characters"
            )
        }
        guard raw.unicodeScalars.allSatisfy({ !CharacterSet.controlCharacters.contains($0) }) else {
            throw HelperOpError.invalidArgs("directory path must not contain control characters")
        }
        guard raw.hasPrefix("/"), !raw.hasPrefix("~"), !raw.contains("://") else {
            throw HelperOpError.invalidArgs("directory path must be an absolute local path")
        }
        guard !raw.contains("//") else {
            throw HelperOpError.invalidArgs("directory path must not contain empty components")
        }
        guard raw == "/" || !raw.hasSuffix("/") else {
            throw HelperOpError.invalidArgs("directory path must not end with a slash")
        }
        let parts = raw.split(separator: "/", omittingEmptySubsequences: false)
        for part in parts where part == ".." || part == "." {
            throw HelperOpError.invalidArgs(
                "directory path must not contain path traversal components"
            )
        }
        return raw
    }

    public static func validateName(_ raw: String) throws -> String {
        guard !raw.isEmpty, raw.unicodeScalars.count <= maxNameChars else {
            throw HelperOpError.invalidArgs(
                "directory row name must be 1...\(maxNameChars) characters"
            )
        }
        guard raw.unicodeScalars.allSatisfy({ !CharacterSet.controlCharacters.contains($0) }) else {
            throw HelperOpError.invalidArgs(
                "directory row name must not contain control characters"
            )
        }
        guard raw != ".", raw != "..", !raw.contains("/"), !raw.contains("\\") else {
            throw HelperOpError.invalidArgs(
                "directory row name must be a single path component"
            )
        }
        guard !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw HelperOpError.invalidArgs("directory row name must not be blank")
        }
        return raw
    }

    public static func join(directory: String, name: String) -> String {
        directory == "/" ? "/" + name : directory + "/" + name
    }

    /// Rejects a row path that is not the directory or a direct child of it.
    public static func validateContained(
        directory: String, name: String, rowPath: String
    ) throws -> String {
        let normalized = try validate(rowPath)
        let expected = join(directory: directory, name: name)
        guard normalized == expected else {
            throw HelperOpError.invalidArgs(
                "directory row path escapes the bound directory"
            )
        }
        return normalized
    }
}

public struct SystemAXLocalPathProbe: AXLocalPathProbing {
    public init() {}

    public func inspect(_ path: String) -> AXLocalPathInfo {
        guard let normalized = try? AXLocalPath.validate(path) else {
            return AXLocalPathInfo(scope: .invalid)
        }
        let lower = normalized.lowercased()
        let heuristic = heuristicScope(lower)
        var isDir: ObjCBool = false
        let exists = FileManager.default.fileExists(atPath: normalized, isDirectory: &isDir)
        if let heuristic {
            return AXLocalPathInfo(
                scope: heuristic, exists: exists, isDirectory: exists && isDir.boolValue,
                isFile: exists && !isDir.boolValue
            )
        }
        guard exists else {
            return AXLocalPathInfo(scope: .missing)
        }
        if let attrs = try? FileManager.default.attributesOfItem(atPath: normalized),
           (attrs[.type] as? FileAttributeType) == .typeSymbolicLink {
            return AXLocalPathInfo(scope: .invalid, exists: true)
        }
        let isFile = !isDir.boolValue
        if let values = try? URL(fileURLWithPath: normalized).resourceValues(
            forKeys: [.volumeIsLocalKey]
        ), let local = values.volumeIsLocal, !local {
            return AXLocalPathInfo(
                scope: .network, exists: true, isDirectory: isDir.boolValue, isFile: isFile
            )
        }
        return AXLocalPathInfo(
            scope: .local, exists: true, isDirectory: isDir.boolValue, isFile: isFile
        )
    }

    private func heuristicScope(_ lower: String) -> AXDirectoryPathScope? {
        if lower == "/network" || lower.hasPrefix("/network/") { return .network }
        if lower.contains("/library/mobile documents") || lower.contains("com~apple~clouddocs") {
            return .icloud
        }
        if lower.contains("/library/cloudstorage") { return .cloud }
        let components = lower.split(separator: "/").map(String.init)
        if components.contains(where: {
            $0.contains("google drive") || $0.contains("googledrive")
                || $0 == "onedrive" || $0.contains("dropbox")
        }) {
            return .drive
        }
        return nil
    }
}
