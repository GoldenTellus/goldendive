import AppKit
import AVFoundation
import CoreGraphics
import Foundation
import GoldendiveNativeCore

extension AppDelegate {
    // MARK: - Existing read-only harness actions

    @objc func requestExtras() {
        status.stringValue = "Requesting microphone + input monitoring..."
        AVCaptureDevice.requestAccess(for: .audio) { granted in
            DispatchQueue.main.async { [weak self] in
                self?.detail.stringValue = "microphone access granted: \(granted)"
            }
        }
        let listening = CGRequestListenEventAccess()
        detail.stringValue = "input monitoring request returned: \(listening)"
    }

    @objc func checkHelper() {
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

    @objc func checkRelayWorker() {
        status.stringValue = "Checking relay worker..."
        let workerPath = Self.currentExecutablePath()
        guard FileManager.default.isExecutableFile(atPath: workerPath) else {
            status.stringValue = "FAIL: relay worker executable not found at \(workerPath)"
            return
        }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result: (String, String)
            do {
                let probe = try RelayLiveSession.probeBridge(executablePath: workerPath)
                result = ("OK: relay worker status received", probe.summary)
            } catch {
                result = ("FAIL: relay worker status error", error.localizedDescription)
            }
            DispatchQueue.main.async {
                self?.status.stringValue = result.0
                self?.detail.stringValue = result.1
            }
        }
    }

    static func currentExecutablePath() -> String {
        if let path = Bundle.main.executablePath, !path.isEmpty {
            return path
        }
        let arg0 = ProcessInfo.processInfo.arguments.first ?? ""
        if arg0.contains("/") {
            return URL(fileURLWithPath: arg0).standardizedFileURL.path
        }
        return arg0
    }

    static func readLine(from handle: FileHandle) -> String? {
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

    static func runHealth(executablePath: String) -> (String, String) {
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
