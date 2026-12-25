import AppKit
import AVFoundation
import ApplicationServices
import CoreGraphics
import Darwin
import Foundation
import GoldendiveNativeCore

// `Goldendive --relay-worker ...` runs the active 5-tap input relay worker
// in-process under this executable's bundle/TCC identity, before AppKit
// initializes any application state or window. The worker receives this
// executable's argv[0] plus the arguments following `--relay-worker`.
func relayWorkerArguments(_ arguments: [String]) -> [String]? {
    guard let index = arguments.firstIndex(of: "--relay-worker") else { return nil }
    let program = arguments.first ?? "Goldendive"
    return [program] + Array(arguments[(index + 1)...])
}

func runRelayWorkerEntry(_ arguments: [String]) -> Int32 {
    var argv: [UnsafeMutablePointer<CChar>?] = arguments.map { strdup($0) }
    argv.append(nil)
    defer {
        for pointer in argv {
            if let pointer { free(pointer) }
        }
    }
    return argv.withUnsafeMutableBufferPointer { buffer in
        gd_worker_entry_main(Int32(buffer.count - 1), buffer.baseAddress)
    }
}

// `Goldendive --helper` serves the JSONL helper protocol from this same
// executable, before AppKit initializes any application state or window.
if CommandLine.arguments.dropFirst().contains("--helper") {
    runHelperEntry()
}
if let workerArgs = relayWorkerArguments(CommandLine.arguments) {
    exit(runRelayWorkerEntry(workerArgs))
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    var window: NSWindow!
    let status = NSTextField(labelWithString: "P0 local harness: ad-hoc signed app with embedded --helper and --relay-worker modes")
    let detail = NSTextField(wrappingLabelWithString: "Live relay is off by default. Use Check helper or Check relay worker for read-only checks; enabling live relay requires explicit confirmation and readiness checks.")
    let liveStatus = NSTextField(wrappingLabelWithString: "Live relay: STOPPED (default off — explicit opt-in required)")
    let readiness = NSTextField(labelWithString: "")
    let enableLive = NSButton(checkboxWithTitle: "Enable live relay (anti-detect)", target: nil, action: nil)
    let highRisk = NSButton(checkboxWithTitle: "Require confirmation for high-risk relay", target: nil, action: nil)
    let confirmButton = NSButton(title: "Confirm next relay", target: nil, action: nil)
    let relaySession = RelayLiveSession()
    var timer: Timer?
    var startRequestID = 0
    var blockedNotice: String?

    func applicationDidFinishLaunching(_ notification: Notification) {
        configureSessionCallbacks()
        buildWindow()
        registerHooks()
        updateReadiness()
        startPeriodicTimer()
    }

    func buildWindow() {
        let rect = NSRect(x: 200, y: 200, width: 760, height: 500)
        window = NSWindow(contentRect: rect, styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        window.title = "goldendive P0 Local Harness"
        let view = NSView(frame: NSRect(x: 0, y: 0, width: 760, height: 500))
        status.frame = NSRect(x: 24, y: 456, width: 712, height: 24)
        status.font = NSFont.boldSystemFont(ofSize: 13)
        detail.frame = NSRect(x: 24, y: 366, width: 712, height: 82)
        liveStatus.frame = NSRect(x: 24, y: 318, width: 712, height: 44)
        liveStatus.font = NSFont.systemFont(ofSize: 12)
        enableLive.frame = NSRect(x: 24, y: 282, width: 290, height: 24)
        enableLive.state = .off
        enableLive.target = self
        enableLive.action = #selector(toggleLiveRelay)
        enableLive.toolTip = "Starts the embedded relay worker after explicit confirmation. Off until you opt in."
        highRisk.frame = NSRect(x: 320, y: 282, width: 416, height: 24)
        highRisk.state = .off
        highRisk.target = self
        highRisk.action = #selector(highRiskToggled)
        highRisk.toolTip = "When on, whitelisted relay candidates are denied until Confirm next relay (one-shot, 3s TTL)."
        readiness.frame = NSRect(x: 24, y: 250, width: 712, height: 20)
        readiness.font = NSFont.systemFont(ofSize: 11)
        confirmButton.frame = NSRect(x: 320, y: 202, width: 180, height: 32)
        confirmButton.target = self
        confirmButton.action = #selector(confirmNextRelay)
        confirmButton.isEnabled = false

        let helper = NSButton(title: "Check helper", target: self, action: #selector(checkHelper))
        helper.frame = NSRect(x: 24, y: 130, width: 140, height: 32)
        let extras = NSButton(title: "Request mic + input monitoring", target: self, action: #selector(requestExtras))
        extras.frame = NSRect(x: 176, y: 130, width: 260, height: 32)
        let relay = NSButton(title: "Check relay worker", target: self, action: #selector(checkRelayWorker))
        relay.frame = NSRect(x: 448, y: 130, width: 180, height: 32)

        let footer = NSTextField(wrappingLabelWithString: "Live relay is default-off and never auto-arms at launch. Stop sends disarm + quit to the worker; app quit stops the worker. Screen lock, session resign, screen/system sleep, or loss of Input Monitoring / Accessibility / Screen Recording / Post Events disarms and stops the worker and requires explicit re-opt-in.")
        footer.frame = NSRect(x: 24, y: 36, width: 712, height: 70)
        footer.font = NSFont.systemFont(ofSize: 11)
        footer.textColor = .secondaryLabelColor

        for subview in [status, detail, liveStatus, enableLive, highRisk, readiness, confirmButton, helper, extras, relay, footer] {
            view.addSubview(subview)
        }
        window.contentView = view
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    func configureSessionCallbacks() {
        relaySession.onPhaseChange = { [weak self] phase, message in
            self?.handlePhaseChange(phase, message)
        }
        relaySession.onStatus = { [weak self] reply in
            self?.handleStatus(reply.raw)
        }
        relaySession.onStatusError = { [weak self] error in
            self?.detail.stringValue = "Live relay status unavailable: \(error)"
        }
    }

    func registerHooks() {
        let distributed = DistributedNotificationCenter.default()
        distributed.addObserver(self, selector: #selector(handleScreenLocked(_:)), name: NSNotification.Name("com.apple.screenIsLocked"), object: nil)
        distributed.addObserver(self, selector: #selector(handleScreenUnlocked(_:)), name: NSNotification.Name("com.apple.screenIsUnlocked"), object: nil)
        let workspace = NSWorkspace.shared.notificationCenter
        workspace.addObserver(self, selector: #selector(handleSessionResign(_:)), name: NSWorkspace.sessionDidResignActiveNotification, object: nil)
        workspace.addObserver(self, selector: #selector(handleScreensSleep(_:)), name: NSWorkspace.screensDidSleepNotification, object: nil)
        workspace.addObserver(self, selector: #selector(handleSystemSleep(_:)), name: NSWorkspace.willSleepNotification, object: nil)
        workspace.addObserver(self, selector: #selector(handleSessionActive(_:)), name: NSWorkspace.sessionDidBecomeActiveNotification, object: nil)
        workspace.addObserver(self, selector: #selector(handleSessionActive(_:)), name: NSWorkspace.didWakeNotification, object: nil)
    }

    func startPeriodicTimer() {
        let t = Timer(timeInterval: 1.0, repeats: true) { [weak self] _ in
            self?.periodicCheck()
        }
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    func applicationWillTerminate(_ notification: Notification) {
        timer?.invalidate()
        timer = nil
        DistributedNotificationCenter.default().removeObserver(self)
        NSWorkspace.shared.notificationCenter.removeObserver(self)
        relaySession.shutdownSync()
    }
}
let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
