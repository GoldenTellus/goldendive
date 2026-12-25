import AppKit
import AVFoundation
import CoreGraphics
import Darwin
import Foundation
import GoldendiveNativeCore

// `Goldendive --relay-worker ...` runs the active 5-tap input relay worker
// in-process under this executable's bundle/TCC identity, before AppKit
// initializes any application state or window. The worker receives this
// executable's argv[0] plus the arguments following `--relay-worker`.
private func relayWorkerArguments(_ arguments: [String]) -> [String]? {
    guard let index = arguments.firstIndex(of: "--relay-worker") else { return nil }
    let program = arguments.first ?? "Goldendive"
    return [program] + Array(arguments[(index + 1)...])
}

private func runRelayWorkerEntry(_ arguments: [String]) -> Int32 {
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
    private var window: NSWindow!
    private let status = NSTextField(labelWithString: "P0 local harness: ad-hoc signed app with embedded --helper and --relay-worker modes")
    private let detail = NSTextField(wrappingLabelWithString: "Click Check helper to verify --helper JSONL health, or Check relay worker to run --relay-worker --status --json (read-only; live relay stays off).")

    func applicationDidFinishLaunching(_ notification: Notification) {
        let rect = NSRect(x: 200, y: 200, width: 720, height: 220)
        window = NSWindow(contentRect: rect, styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        window.title = "goldendive P0 Local Harness"
        let view = NSView(frame: NSRect(x: 0, y: 0, width: 720, height: 220))
        status.frame = NSRect(x: 24, y: 150, width: 672, height: 24)
        detail.frame = NSRect(x: 24, y: 72, width: 672, height: 68)
        let button = NSButton(title: "Check helper", target: self, action: #selector(checkHelper))
        button.frame = NSRect(x: 24, y: 24, width: 140, height: 32)
        let extras = NSButton(title: "Request mic + input monitoring", target: self, action: #selector(requestExtras))
        extras.frame = NSRect(x: 176, y: 24, width: 260, height: 32)
        let relay = NSButton(title: "Check relay worker", target: self, action: #selector(checkRelayWorker))
        relay.frame = NSRect(x: 448, y: 24, width: 160, height: 32)
        view.addSubview(status)
        view.addSubview(detail)
        view.addSubview(button)
        view.addSubview(extras)
        view.addSubview(relay)
        window.contentView = view
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    @objc private func requestExtras() {
        status.stringValue = "Requesting microphone + input monitoring..."
        AVCaptureDevice.requestAccess(for: .audio) { granted in
            DispatchQueue.main.async { [weak self] in
                self?.detail.stringValue = "microphone access granted: \(granted)"
            }
        }
        let listening = CGRequestListenEventAccess()
        detail.stringValue = "input monitoring request returned: \(listening)"
    }

    @objc private func checkHelper() {
        status.stringValue = "Checking helper..."
        let helperPath = Self.currentExecutablePath()
        guard FileManager.default.isExecutableFile(atPath: helperPath) else {
            status.stringValue = "FAIL: helper executable not found at \(helperPath)"
            return
        }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = Self.runHealth(executablePath: helperPath)
            DispatchQueue.main.async {
                self?.status.stringValue = result.0
                self?.detail.stringValue = result.1
            }
        }
    }

    @objc private func checkRelayWorker() {
        status.stringValue = "Checking relay worker..."
        let workerPath = Self.currentExecutablePath()
        guard FileManager.default.isExecutableFile(atPath: workerPath) else {
            status.stringValue = "FAIL: relay worker executable not found at \(workerPath)"
            return
        }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = Self.runRelayStatus(executablePath: workerPath)
            DispatchQueue.main.async {
                self?.status.stringValue = result.0
                self?.detail.stringValue = result.1
            }
        }
    }

    private static func currentExecutablePath() -> String {
        if let path = Bundle.main.executablePath, !path.isEmpty {
            return path
        }
        let arg0 = ProcessInfo.processInfo.arguments.first ?? ""
        if arg0.contains("/") {
            return URL(fileURLWithPath: arg0).standardizedFileURL.path
        }
        return arg0
    }

    private static func readLine(from handle: FileHandle) -> String? {
        var bytes = Data()
        while true {
            let chunk = handle.readData(ofLength: 1)
            if chunk.isEmpty {
                return bytes.isEmpty ? nil : String(data: bytes, encoding: .utf8)
            }
            if chunk[0] == 0x0A {
                return String(data: bytes, encoding: .utf8)
            }
            bytes.append(chunk)
        }
    }

    private static func runHealth(executablePath: String) -> (String, String) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executablePath)
        process.arguments = ["--helper"]
        let stdin = Pipe()
        let stdout = Pipe()
        process.standardInput = stdin
        process.standardOutput = stdout
        process.standardError = FileHandle.nullDevice
        var env = ProcessInfo.processInfo.environment
        env.removeValue(forKey: "GOLDENDIVE_HELPER_TOKEN")
        process.environment = env
        do {
            try process.run()
        } catch {
            return ("FAIL: launch error", "\(error)")
        }
        guard let request = "{\"id\":1,\"op\":\"health\"}\n".data(using: .utf8) else {
            process.terminate()
            return ("FAIL: helper request", "could not encode health request")
        }
        stdin.fileHandleForWriting.write(request)
        let reply = readLine(from: stdout.fileHandleForReading) ?? "<no reply>"
        process.terminate()
        process.waitUntilExit()
        let ok = reply.contains("\"ok\":true")
        return (ok ? "OK: helper health reply received" : "FAIL: helper health error", "health: \(reply)")
    }

    private static func runRelayStatus(executablePath: String) -> (String, String) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executablePath)
        process.arguments = ["--relay-worker", "--status", "--json"]
        let stdout = Pipe()
        process.standardOutput = stdout
        process.standardError = FileHandle.nullDevice
        do {
            try process.run()
        } catch {
            return ("FAIL: relay worker launch error", "\(error)")
        }
        let data = stdout.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let text = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard process.terminationStatus == 0,
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return ("FAIL: relay worker status error", "rc=\(process.terminationStatus) \(text.prefix(240))")
        }
        let bridge = obj["bridge"] as? [String: Any] ?? [:]
        let preflight = obj["preflight"] as? [String: Any] ?? [:]
        let ready = bridge["ready"] as? Bool ?? false
        let bridgeDetail = bridge["detail"] as? String ?? "unknown"
        let mode = obj["mode"] as? String ?? "status"
        let summary = "mode=\(mode) bridge_ready=\(ready) detail=\(bridgeDetail) "
            + "listen=\(preflight["listen"] ?? false) post=\(preflight["post"] ?? false) "
            + "screen=\(preflight["screen_recording"] ?? false) ax=\(preflight["ax_trusted"] ?? false)"
        return ("OK: relay worker status received", summary)
    }
}
let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
