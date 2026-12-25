import Foundation

extension InputService {
    /// Watches whether background input made the target grab the front. If it did
    /// and no new window/panel appeared, restores the previous front app.
    func focusGuard(
        previousFront: pid_t?, targetPID: pid_t, before: FocusWindowSnapshot, waitMs: Int
    ) -> [String: Any] {
        guard let previousFront, previousFront != targetPID else { return [:] }
        let start = Date()
        let deadline = start.addingTimeInterval(Double(waitMs) / 1000.0)
        var stolen = false
        while true {
            if backend.frontmostPID() == targetPID { stolen = true; break }
            if Date() >= deadline { break }
            backend.pause(milliseconds: 15)
        }
        guard stolen else {
            return ["focusTaken": false, "frontChanged": false]
        }
        let elapsed = Int(Date().timeIntervalSince(start) * 1000)
        let after = backend.windowSnapshot(pid: targetPID)
        if FocusWindowSnapshot.openedNewWindow(before: before, after: after) {
            return [
                "focusTaken": true, "focusMs": elapsed, "frontChanged": true,
                "frontChangedReason": "target opened a new window or panel"
            ]
        }
        var restored = false
        for _ in 0..<2 {
            _ = backend.activate(pid: previousFront)
            backend.pause(milliseconds: 50)
            if backend.frontmostPID() == previousFront { restored = true; break }
        }
        let totalMs = Int(Date().timeIntervalSince(start) * 1000)
        return [
            "focusTaken": true, "focusMs": totalMs, "frontChanged": true,
            "frontChangedReason": restored ? "restored previous front app" : "could not restore previous front app"
        ]
    }
}
