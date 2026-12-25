import AppKit
import Foundation

extension AppDelegate {
    // MARK: - Lock / TCC hooks

    func periodicCheck() {
        let perms = RelayLiveSession.currentPermissions()
        readiness.stringValue = perms.summary
        guard relaySession.phase == .running || relaySession.phase == .starting else { return }
        if RelayLiveSession.isSessionLocked() {
            handleBlocked("Screen/session locked")
            return
        }
        if !perms.missing.isEmpty {
            handleBlocked("Required permissions lost: \(perms.missing.joined(separator: ", "))")
            return
        }
        relaySession.pollStatus()
    }

    func handleBlocked(_ reason: String) {
        if !Thread.isMainThread {
            DispatchQueue.main.async { [weak self] in self?.handleBlocked(reason) }
            return
        }
        if relaySession.phase == .blocked { return }
        blockedNotice = reason
        startRequestID += 1
        let message = "\(reason); live relay disarmed and stopped. Re-enable explicitly after resolving."
        if relaySession.process != nil || relaySession.isRunning || relaySession.phase == .starting {
            stopLiveRelay(reason: message, blocked: true)
        } else {
            enableLive.state = .off
            enableLive.isEnabled = true
            confirmButton.isEnabled = false
            liveStatus.stringValue = "Live relay: STOPPED (BLOCKED)"
            detail.stringValue = "\(reason); live relay remains OFF and requires explicit re-opt-in."
        }
    }

    @objc func handleScreenLocked(_ notification: Notification) {
        handleBlocked("Screen locked")
    }

    @objc func handleSessionResign(_ notification: Notification) {
        handleBlocked("Session resigned active")
    }

    @objc func handleScreensSleep(_ notification: Notification) {
        handleBlocked("Screens slept")
    }

    @objc func handleSystemSleep(_ notification: Notification) {
        handleBlocked("System sleep")
    }

    @objc func handleScreenUnlocked(_ notification: Notification) {
        notifyUnlocked()
    }

    @objc func handleSessionActive(_ notification: Notification) {
        notifyUnlocked()
    }

    func notifyUnlocked() {
        let update = { [weak self] in
            guard let self else { return }
            guard self.relaySession.phase != .running && self.relaySession.phase != .starting else { return }
            if self.blockedNotice != nil {
                self.detail.stringValue = "Session unlocked; live relay remains OFF until you explicitly re-enable it."
            }
        }
        if Thread.isMainThread { update() } else { DispatchQueue.main.async(execute: update) }
    }

    func updateReadiness() {
        readiness.stringValue = RelayLiveSession.currentPermissions().summary
    }

}
