import AppKit
import AVFoundation
import CoreGraphics
import Foundation
import GoldendiveNativeCore

// `Goldendive --helper` serves the JSONL helper protocol from this same
// executable, before AppKit initializes any application state or window.
if CommandLine.arguments.dropFirst().contains("--helper") {
    runHelperEntry()
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var window: NSWindow!
    private let status = NSTextField(labelWithString: "P0 local harness: ad-hoc signed app with embedded --helper mode")
    private let detail = NSTextField(wrappingLabelWithString: "Click Check helper to spawn this executable with --helper and verify the JSONL health reply.")

    func applicationDidFinishLaunching(_ notification: Notification) {
        let rect = NSRect(x: 200, y: 200, width: 560, height: 220)
        window = NSWindow(contentRect: rect, styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        window.title = "goldendive P0 Local Harness"
        let view = NSView(frame: NSRect(x: 0, y: 0, width: 560, height: 220))
        status.frame = NSRect(x: 24, y: 150, width: 512, height: 24)
        detail.frame = NSRect(x: 24, y: 72, width: 512, height: 68)
        let button = NSButton(title: "Check helper", target: self, action: #selector(checkHelper))
        button.frame = NSRect(x: 24, y: 24, width: 140, height: 32)
        let extras = NSButton(title: "Request mic + input monitoring", target: self, action: #selector(requestExtras))
        extras.frame = NSRect(x: 176, y: 24, width: 260, height: 32)
        view.addSubview(status)
        view.addSubview(detail)
        view.addSubview(button)
        view.addSubview(extras)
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
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
