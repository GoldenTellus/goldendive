import AppKit
import Foundation
import GoldendiveNativeCore

extension AppDelegate {
    func handlePhaseChange(_ phase: RelayLiveSession.Phase, _ message: String) {
        switch phase {
        case .starting:
            liveStatus.stringValue = "Live relay: STARTING (pid \(relaySession.pid ?? 0))"
            enableLive.state = .on
            enableLive.isEnabled = false
            highRisk.isEnabled = false
            confirmButton.isEnabled = false
        case .running:
            liveStatus.stringValue = "Live relay: RUNNING (pid \(relaySession.pid ?? 0))"
            enableLive.state = .on
            enableLive.isEnabled = true
            highRisk.isEnabled = true
            confirmButton.isEnabled = true
            relaySession.pollStatus()
        case .stopping:
            liveStatus.stringValue = "Live relay: STOPPING..."
            enableLive.state = .off
            enableLive.isEnabled = false
            highRisk.isEnabled = false
            confirmButton.isEnabled = false
        case .blocked:
            liveStatus.stringValue = "Live relay: STOPPED (BLOCKED)"
            enableLive.state = .off
            let workerActive = relaySession.isRunning
            enableLive.isEnabled = !workerActive
            highRisk.isEnabled = !workerActive
            confirmButton.isEnabled = false
        case .stopped:
            liveStatus.stringValue = "Live relay: STOPPED"
            enableLive.state = .off
            enableLive.isEnabled = true
            highRisk.isEnabled = true
            confirmButton.isEnabled = false
        }
        if !message.isEmpty { detail.stringValue = message }
        updateReadiness()
    }

    func handleStatus(_ obj: [String: Any]) {
        if relaySession.phase == .starting {
            relaySession.markRunningIfNeeded()
            handlePhaseChange(.running, "Relay worker control socket ready.")
        }
        let pidText = relaySession.pid.map { "pid=\($0)" } ?? "pid=?"
        liveStatus.stringValue = "Live relay: RUNNING (\(pidText))\n\(RelayLiveSession.summary(from: obj))"
    }

    @objc func highRiskToggled() {
        let on = highRisk.state == .on
        guard relaySession.phase == .running else {
            detail.stringValue = on
                ? "High-risk confirmation will be enforced when live relay starts."
                : "High-risk confirmation is off."
            return
        }
        highRisk.isEnabled = false
        relaySession.sendControl(on ? "high-risk on" : "high-risk off") { [weak self] reply, error in
            guard let self else { return }
            if self.relaySession.phase == .running { self.highRisk.isEnabled = true }
            if let error {
                self.highRisk.state = on ? .off : .on
                self.detail.stringValue = "Failed to update high-risk policy: \(error)"
            } else if let reply, !RelayLiveSession.jsonBool(reply.raw["ok"]) {
                self.highRisk.state = on ? .off : .on
                self.detail.stringValue = "High-risk policy rejected by worker: \(reply.raw)"
            } else {
                self.detail.stringValue = on
                    ? "High-risk mode ON: relay candidates require Confirm next relay (one-shot, 3s TTL)."
                    : "High-risk mode OFF."
                self.relaySession.pollStatus()
            }
        }
    }

    @objc func confirmNextRelay() {
        guard relaySession.phase == .running else {
            detail.stringValue = "Start live relay before confirming a relay."
            return
        }
        confirmButton.isEnabled = false
        relaySession.sendControl("confirm") { [weak self] reply, error in
            guard let self else { return }
            if self.relaySession.phase == .running { self.confirmButton.isEnabled = true }
            if let error {
                self.detail.stringValue = "Confirm failed: \(error)"
            } else if let reply, !RelayLiveSession.jsonBool(reply.raw["ok"]) {
                self.detail.stringValue = "Confirm rejected by worker: \(reply.raw)"
            } else {
                self.detail.stringValue = "Next whitelisted relay confirmed (one-shot, 3s TTL)."
                self.relaySession.pollStatus()
            }
        }
    }

}
