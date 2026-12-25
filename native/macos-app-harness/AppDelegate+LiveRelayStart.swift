import AppKit
import Foundation
import GoldendiveNativeCore

extension AppDelegate {
    // MARK: - Live relay UI flow

    @objc func toggleLiveRelay() {
        if enableLive.state == .on {
            beginStartFlow()
        } else {
            stopLiveRelay(reason: "Live relay stopped by user; worker disarmed and quit.", blocked: false)
        }
    }

    func beginStartFlow() {
        startRequestID += 1
        let requestID = startRequestID
        enableLive.isEnabled = false
        highRisk.isEnabled = false
        confirmButton.isEnabled = false
        liveStatus.stringValue = "Live relay: CHECKING prerequisites..."
        detail.stringValue = "Checking TCC permissions, bridge readiness and per-user relay paths..."
        if RelayLiveSession.isSessionLocked() {
            abortStart("Session is locked; live relay cannot start. Unlock and opt in again.")
            return
        }
        let perms = RelayLiveSession.currentPermissions()
        if !perms.missing.isEmpty {
            abortStart("Missing required TCC permissions: \(perms.missing.joined(separator: ", ")). Enable them for Goldendive in System Settings, then try again.")
            return
        }
        let paths: RelayPaths
        do {
            paths = try RelayPathPrep.prepare()
        } catch {
            abortStart("Could not prepare per-user relay paths: \(error.localizedDescription)")
            return
        }
        let executable = Self.currentExecutablePath()
        let wantHighRisk = highRisk.state == .on
        DispatchQueue.global(qos: .userInitiated).async {
            var probe: RelayBridgeProbe?
            var failure: String?
            do {
                probe = try RelayLiveSession.probeBridge(executablePath: executable)
            } catch {
                failure = error.localizedDescription
            }
            DispatchQueue.main.async { [weak self] in
                guard let self, self.startRequestID == requestID else { return }
                guard let probe else {
                    self.abortStart("Could not verify relay worker/bridge prerequisites: \(failure ?? "unknown error")")
                    return
                }
                guard probe.ready else {
                    self.abortStart("VHID bridge is not ready: \(probe.detail). Ensure the bridge/driver is running, then try again.")
                    return
                }
                if RelayLiveSession.isSessionLocked() {
                    self.abortStart("Session locked during prerequisite check; live relay remains off.")
                    return
                }
                let nowPerms = RelayLiveSession.currentPermissions()
                if !nowPerms.missing.isEmpty {
                    self.abortStart("Required TCC permissions changed: \(nowPerms.missing.joined(separator: ", ")).")
                    return
                }
                self.presentStartConfirmation(paths: paths, probe: probe, highRisk: wantHighRisk, requestID: requestID)
            }
        }
    }

    func presentStartConfirmation(paths: RelayPaths, probe: RelayBridgeProbe, highRisk: Bool, requestID: Int) {
        let alert = NSAlert()
        alert.messageText = "Start live input relay (anti-detect)?"
        var info = """
        Live relay is OFF by default. Starting it launches Goldendive's embedded relay worker as a child process.

        Only events from whitelisted goldendive processes that match the event-shape rules may be relayed through the virtual HID bridge. Physical input stays passthrough.

        Required: Input Monitoring, Accessibility, Screen Recording, Post Events, and a ready VHID bridge. Current: \(RelayLiveSession.currentPermissions().summary); bridge ready (\(probe.detail)).

        The worker is disarmed and stopped immediately if the screen locks, the session sleeps, or any required permission is lost. Live relay stays OFF until you explicitly opt in again.
        """
        if highRisk {
            info += "\n\nHigh-risk confirmation is ON: whitelisted relay candidates are denied until you press \"Confirm next relay\" (one-shot, 3 second TTL)."
        }
        alert.informativeText = info
        alert.alertStyle = .warning
        let cancel = alert.addButton(withTitle: "Cancel")
        _ = alert.addButton(withTitle: "Start Live Relay")
        cancel.keyEquivalent = "\r"
        alert.beginSheetModal(for: window) { [weak self] response in
            guard let self, self.startRequestID == requestID else { return }
            if response == .alertSecondButtonReturn {
                self.startWorker(paths: paths, highRisk: highRisk)
            } else {
                self.cancelStart()
            }
        }
    }

    func startWorker(paths: RelayPaths, highRisk: Bool) {
        if RelayLiveSession.isSessionLocked() {
            abortStart("Session locked; live relay was not started.")
            return
        }
        let perms = RelayLiveSession.currentPermissions()
        if !perms.missing.isEmpty {
            abortStart("Permissions changed before start: \(perms.missing.joined(separator: ", ")).")
            return
        }
        do {
            try relaySession.start(
                executablePath: Self.currentExecutablePath(),
                paths: paths,
                highRisk: highRisk
            )
            blockedNotice = nil
            enableLive.state = .on
            detail.stringValue = "Worker started. Audit: \(paths.auditFile); control socket: \(paths.controlSocket)"
        } catch {
            abortStart("Failed to launch relay worker: \(error.localizedDescription)")
        }
    }

    func cancelStart() {
        startRequestID += 1
        enableLive.state = .off
        enableLive.isEnabled = true
        highRisk.isEnabled = true
        confirmButton.isEnabled = false
        liveStatus.stringValue = "Live relay: STOPPED (default off — explicit opt-in required)"
        detail.stringValue = "Start cancelled; live relay remains off."
    }

    func abortStart(_ message: String) {
        startRequestID += 1
        enableLive.state = .off
        enableLive.isEnabled = true
        highRisk.isEnabled = true
        confirmButton.isEnabled = false
        liveStatus.stringValue = "Live relay: STOPPED (blocked)"
        detail.stringValue = message
        let alert = NSAlert()
        alert.messageText = "Cannot start live relay"
        alert.informativeText = message
        alert.alertStyle = .warning
        alert.addButton(withTitle: "OK")
        alert.beginSheetModal(for: window)
    }

    func stopLiveRelay(reason: String, blocked: Bool) {
        startRequestID += 1
        relaySession.stop(reason: reason, blocked: blocked)
    }

}
