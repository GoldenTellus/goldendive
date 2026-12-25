import Foundation

/// Parsed `open` target classification (scope C-04 / SD-44).
/// URL scheme, IDN/TLD and argument bounds are already validated by the Rust
/// line parser; the helper re-checks bounds, control characters and schemes
/// fail-closed for direct helper/MCP callers.
public enum OpenTarget: Equatable {
    case url(URL, scheme: String)
    case filesystem(path: String, kind: String)
    case app(query: String)

    public static let allowedSchemes: Set<String> = ["http", "https", "mailto"]
    public static let maxChars = 200

    public static func parse(_ raw: String) throws -> OpenTarget {
        guard !raw.isEmpty else {
            throw HelperOpError.invalidArgs("open requires a non-empty target")
        }
        if raw.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) {
            throw HelperOpError.invalidArgs(
                "open target must be printable without control characters"
            )
        }
        let trimmed = raw.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty else {
            throw HelperOpError.invalidArgs("open requires a non-empty target")
        }
        guard trimmed.unicodeScalars.count <= maxChars else {
            throw HelperOpError.invalidArgs("open target exceeds \(maxChars) characters")
        }
        if let scheme = schemePrefix(trimmed) {
            guard allowedSchemes.contains(scheme) else {
                throw HelperOpError.denied(
                    "open_scheme_refused: use an HTTP or HTTPS link or a mailto draft"
                )
            }
            guard let url = validURL(trimmed, scheme: scheme) else {
                throw HelperOpError.invalidArgs(
                    "open_invalid_url: check the address and encode spaces as %20"
                )
            }
            return .url(url, scheme: scheme)
        }
        let expanded = (trimmed as NSString).expandingTildeInPath
        if isAppBundlePath(trimmed, expanded: expanded) {
            return .app(query: expanded)
        }
        if let kind = try existingPathKind(expanded) {
            return .filesystem(path: expanded, kind: kind)
        }
        if looksLikePath(trimmed) {
            throw HelperOpError.notFound("path not found: \(HelperText.sanitize(trimmed, limit: 80))")
        }
        return .app(query: trimmed)
    }

    private static func validURL(_ target: String, scheme: String) -> URL? {
        if target.unicodeScalars.contains(where: isBadURLScalar) { return nil }
        guard let url = URL(string: target),
              url.scheme?.lowercased() == scheme else { return nil }
        if scheme == "mailto" {
            // Validate the raw address rather than URL.path: Foundation's
            // non-hierarchical path parsing differs across macOS versions.
            let rest = String(target.dropFirst("mailto:".count))
            let address = rest.split(
                separator: "?", maxSplits: 1, omittingEmptySubsequences: false
            ).first.map(String.init) ?? ""
            guard !target.contains("#"), let at = address.firstIndex(of: "@"),
                  at != address.startIndex,
                  address.index(after: at) != address.endIndex,
                  !address.contains("/"), !address.contains(":") else { return nil }
            return url
        }
        guard let host = url.host, !host.isEmpty else { return nil }
        return url
    }

    private static func isBadURLScalar(_ scalar: Unicode.Scalar) -> Bool {
        if CharacterSet.whitespaces.contains(scalar) { return true }
        return [34, 60, 62, 92].contains(scalar.value)
    }

    private static func existingPathKind(_ path: String) throws -> String? {
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory) else {
            return nil
        }
        if isDirectory.boolValue { return "folder" }
        let resolved = URL(fileURLWithPath: path).resolvingSymlinksInPath().path
        let attrs = try? FileManager.default.attributesOfItem(atPath: resolved)
        if let type = attrs?[.type] as? FileAttributeType, type == .typeRegular {
            return "file"
        }
        throw HelperOpError.invalidArgs("open target path is not a file or folder")
    }

    private static func looksLikePath(_ target: String) -> Bool {
        target.contains("/") || target.hasPrefix("~") || target.hasPrefix(".")
    }

    /// `.app` paths are resolved as applications (even when the bundle is not
    /// running) rather than opened as a folder.
    private static func isAppBundlePath(_ raw: String, expanded: String) -> Bool {
        guard looksLikePath(raw) || looksLikePath(expanded) else { return false }
        return URL(fileURLWithPath: expanded).pathExtension.lowercased() == "app"
    }

    /// Matches `^[A-Za-z][A-Za-z0-9+.-]*:`; returns the lowercased scheme.
    private static func schemePrefix(_ target: String) -> String? {
        let scalars = Array(target.unicodeScalars)
        guard let first = scalars.first, isAsciiAlpha(first) else { return nil }
        var index = 1
        while index < scalars.count {
            let scalar = scalars[index]
            if isAsciiAlnum(scalar) || [43, 45, 46].contains(scalar.value) {
                index += 1
                continue
            }
            break
        }
        guard index < scalars.count, scalars[index].value == 58 else { return nil }
        let scheme = String(String.UnicodeScalarView(scalars[0..<index])).lowercased()
        return scheme
    }

    private static func isAsciiAlpha(_ scalar: Unicode.Scalar) -> Bool {
        (65...90).contains(scalar.value) || (97...122).contains(scalar.value)
    }

    private static func isAsciiAlnum(_ scalar: Unicode.Scalar) -> Bool {
        isAsciiAlpha(scalar) || (48...57).contains(scalar.value)
    }
}
