import AppKit
import ApplicationServices
import Foundation

/// Injectable directory side effects for Finder windows/folders. Tests use a
/// stub; production uses `SystemAXDirectoryBackend` (public AX reads/actions,
/// NSWorkspace activation; never pointer injection and never AXValue).
public protocol AXDirectoryBackend {
    func windows(pid: pid_t, app: String) throws -> [AXDirectoryWindowSnapshot]
    func openFolder(row: AXDirectoryRawRow, gesture: AXDirectoryGesture, pid: pid_t) throws -> Bool
    func activateApp(pid: pid_t) throws -> Bool
    func frontmostPID() -> pid_t?
    func pause(milliseconds: Int)
}

/// Best-effort real Finder backend: reads bounded live AX elements, derives
/// rows from AXRow elements and the window's `AXDocument` path (a URL string,
/// not AXValue), opens rows with the native AX `AXOpen`/`AXPress` action and
/// activates cloud/Drive apps through NSWorkspace. No pointer fallback/retry.
public struct SystemAXDirectoryBackend: AXDirectoryBackend {
    private let live: AXLiveBackend

    public init(live: AXLiveBackend = SystemAXLiveBackend()) {
        self.live = live
    }

    public func windows(pid: pid_t, app: String) throws -> [AXDirectoryWindowSnapshot] {
        let elements = try live.elements(pid: pid, limits: AXTreeLimits())
        let windowElements = elements.filter { $0.role == "AXWindow" || $0.role == "AXSheet" }
        let path = documentPath(pid: pid)
        let titles = windowElements.isEmpty
            ? [app]
            : windowElements.map { $0.title.isEmpty ? app : $0.title }
        var rowsByHandle: [ObjectIdentifier: (AXLiveElement, String)] = [:]
        for element in elements {
            if element.role == "AXRow" {
                let key = ObjectIdentifier(element.handle)
                let name = element.title.isEmpty ? element.label : element.title
                if !element.isSecure, !name.isEmpty {
                    rowsByHandle[key] = (element, name)
                }
            }
        }
        var namesByRow: [ObjectIdentifier: String] = [:]
        for element in elements where !element.isSecure {
            let name = !element.title.isEmpty ? element.title : element.label
            guard !name.isEmpty else { continue }
            var current: AXLiveElement? = element
            var depth = 0
            while let candidate = current, depth < 24 {
                let key = ObjectIdentifier(candidate.handle)
                if rowsByHandle[key] != nil {
                    if namesByRow[key] == nil { namesByRow[key] = name }
                    break
                }
                current = live.parent(of: candidate)
                depth += 1
            }
        }
        var rows: [AXDirectoryRawRow] = []
        for element in elements where element.role == "AXRow" {
            let key = ObjectIdentifier(element.handle)
            guard let (rowElement, rowName) = rowsByHandle[key] else { continue }
            let name = namesByRow[key] ?? rowName
            guard (try? AXLocalPath.validateName(name)) != nil else { continue }
            let rowPath = path.map { AXLocalPath.join(directory: $0, name: name) }
            var isDir: ObjCBool = false
            let exists = rowPath.map {
                FileManager.default.fileExists(atPath: $0, isDirectory: &isDir)
            } ?? false
            let kind = exists ? (isDir.boolValue ? "folder" : "file") : "other"
            rows.append(AXDirectoryRawRow(
                name: name, kind: kind, path: rowPath, frame: rowElement.frame,
                secure: rowElement.isSecure
            ))
            if rows.count >= AXTreeLimits().maxChildrenPerList { break }
        }
        let truncated = elements.count >= AXTreeLimits().maxElements
        return [AXDirectoryWindowSnapshot(
            title: titles.first ?? app, path: path,
            frame: windowElements.first?.frame, rows: rows, truncated: truncated
        )]
    }

    public func openFolder(
        row: AXDirectoryRawRow, gesture: AXDirectoryGesture, pid: pid_t
    ) throws -> Bool {
        _ = gesture
        let elements = try live.elements(pid: pid, limits: AXTreeLimits())
        let match = elements.first { element in
            guard !element.isSecure else { return false }
            let name = !element.title.isEmpty ? element.title : element.label
            return name == row.name && !element.isMenuBarItem
        }
        guard let element = match else { return false }
        let available = live.actions(of: element)
        let action = available.contains("AXOpen") ? "AXOpen"
            : (available.contains("AXPress") ? "AXPress" : nil)
        guard let action else { return false }
        do {
            return try live.perform(action: action, on: element)
        } catch AXLiveError.permission {
            throw HelperOpError.permission("accessibility permission is not granted")
        } catch {
            throw HelperOpError.failed("native folder open failed")
        }
    }

    public func activateApp(pid: pid_t) throws -> Bool {
        guard let app = NSRunningApplication(processIdentifier: pid) else { return false }
        return app.activate(options: [.activateAllWindows])
    }

    public func frontmostPID() -> pid_t? {
        NSWorkspace.shared.frontmostApplication?.processIdentifier
    }

    public func pause(milliseconds: Int) {
        usleep(useconds_t(max(0, milliseconds) * 1000))
    }

    /// Reads the window `AXDocument` URL (not AXValue) for the current folder path.
    private func documentPath(pid: pid_t) -> String? {
        let app = AXUIElementCreateApplication(pid)
        var windowRef: CFTypeRef?
        guard AXUIElementCopyAttributeValue(
            app, kAXMainWindowAttribute as CFString, &windowRef
        ) == .success, let windowRef,
            CFGetTypeID(windowRef) == AXUIElementGetTypeID() else { return nil }
        var docRef: CFTypeRef?
        guard AXUIElementCopyAttributeValue(
            windowRef as! AXUIElement, "AXDocument" as CFString, &docRef
        ) == .success, let docRef else { return nil }
        let raw: String?
        if let string = docRef as? String {
            raw = string
        } else if let url = docRef as? URL {
            raw = url.path
        } else {
            raw = nil
        }
        guard let raw, !raw.isEmpty else { return nil }
        if raw.hasPrefix("file://"), let url = URL(string: raw) {
            return url.path
        }
        return raw.hasPrefix("/") ? raw : nil
    }
}
