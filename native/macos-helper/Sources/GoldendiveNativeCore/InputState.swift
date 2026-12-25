import ApplicationServices
import Foundation

public enum AXElementIdentity {
    public static func equal(_ lhs: AXLiveElement, _ rhs: AXLiveElement) -> Bool {
        if CFGetTypeID(lhs.handle as CFTypeRef) == AXUIElementGetTypeID(),
           CFGetTypeID(rhs.handle as CFTypeRef) == AXUIElementGetTypeID() {
            return CFEqual(lhs.handle as CFTypeRef, rhs.handle as CFTypeRef)
        }
        return lhs.handle === rhs.handle
    }
}

/// Remembers the element (and its first ancestors) the last click in an app hit.
/// Used by `typetarget` and `type` to choose the clicked field or to accept keys
/// landing on a clicked non-field element. Entries older than `maxAge` are ignored.
public final class ClickedTargetStore: @unchecked Sendable {
    public static let maxAge: TimeInterval = 120

    private struct Entry {
        let element: AXLiveElement?
        let field: AXLiveElement?
        let chain: [AXLiveElement]
        let at: Date
    }

    private var entries: [pid_t: Entry] = [:]

    public init() {}

    public func record(
        pid: pid_t, element: AXLiveElement?, chain: [AXLiveElement], at: Date = Date()
    ) {
        let safeElement = element?.isSecure == true ? nil : element
        let safeChain = chain.filter { !$0.isSecure }
        let field = safeChain.first { $0.isEditableField && !$0.isSecure }
            ?? (safeElement?.isEditableField == true ? safeElement : nil)
        entries[pid] = Entry(element: safeElement, field: field, chain: safeChain, at: at)
    }

    public func record(
        pid: pid_t, element: AXLiveElement?, field: AXLiveElement?,
        chain: [AXLiveElement], at: Date = Date()
    ) {
        let safeElement = element?.isSecure == true ? nil : element
        let safeChain = chain.filter { !$0.isSecure }
        let explicitField = field?.isSecure == true ? nil : field
        let safeField = explicitField
            ?? safeChain.first { $0.isEditableField && !$0.isSecure }
            ?? (safeElement?.isEditableField == true ? safeElement : nil)
        entries[pid] = Entry(element: safeElement, field: safeField, chain: safeChain, at: at)
    }

    public func clickedField(pid: pid_t, at now: Date = Date()) -> AXLiveElement? {
        guard let entry = validEntry(pid: pid, at: now), let field = entry.field else {
            return nil
        }
        guard !field.isSecure, field.isEditableField else { return nil }
        return field
    }

    public func clickedElement(pid: pid_t, at now: Date = Date()) -> AXLiveElement? {
        validEntry(pid: pid, at: now)?.element
    }

    public func depth(of focus: AXLiveElement, pid: pid_t, at now: Date = Date()) -> Int? {
        guard let entry = validEntry(pid: pid, at: now) else { return nil }
        return entry.chain.firstIndex { AXElementIdentity.equal($0, focus) }
    }

    public func clear(pid: pid_t) {
        entries.removeValue(forKey: pid)
    }

    public func reset() {
        entries.removeAll()
    }

    private func validEntry(pid: pid_t, at now: Date) -> Entry? {
        guard let entry = entries[pid] else { return nil }
        guard now.timeIntervalSince(entry.at) <= ClickedTargetStore.maxAge else {
            entries.removeValue(forKey: pid)
            return nil
        }
        return entry
    }
}
