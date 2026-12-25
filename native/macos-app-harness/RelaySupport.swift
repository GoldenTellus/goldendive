import ApplicationServices
import CoreGraphics
import Foundation

struct RelayPermissions: Equatable, Sendable {
    let listen: Bool
    let post: Bool
    let screen: Bool
    let accessibility: Bool

    var missing: [String] {
        var names: [String] = []
        if !listen { names.append("Input Monitoring") }
        if !accessibility { names.append("Accessibility") }
        if !screen { names.append("Screen Recording") }
        if !post { names.append("Post Events") }
        return names
    }

    var summary: String {
        "TCC: Input Monitoring=\(listen ? "on" : "off") Accessibility=\(accessibility ? "on" : "off") "
            + "Screen Recording=\(screen ? "on" : "off") Post Events=\(post ? "on" : "off")"
    }
}

struct RelayBridgeProbe: Sendable {
    let ready: Bool
    let detail: String
    let summary: String
}

enum RelaySessionError: LocalizedError {
    case bridgeProbe(String)
    case launch(String)
    case notRunning

    var errorDescription: String? {
        switch self {
        case .bridgeProbe(let detail): return "relay status failed: \(detail)"
        case .launch(let detail): return "relay worker launch failed: \(detail)"
        case .notRunning: return "live relay worker is not running"
        }
    }
}

extension RelayLiveSession {
    static func currentPermissions() -> RelayPermissions {
        RelayPermissions(
            listen: CGPreflightListenEventAccess(),
            post: CGPreflightPostEventAccess(),
            screen: CGPreflightScreenCaptureAccess(),
            accessibility: AXIsProcessTrusted()
        )
    }

    static func isSessionLocked() -> Bool {
        guard let raw = CGSessionCopyCurrentDictionary() else { return false }
        let dict = raw as NSDictionary
        if let locked = dict["CGSSessionScreenIsLocked"] {
            if let b = locked as? Bool, b { return true }
            if let n = locked as? NSNumber, n.boolValue { return true }
        }
        if let onConsole = dict["kCGSSessionOnConsoleKey"] {
            if let b = onConsole as? Bool, !b { return true }
            if let n = onConsole as? NSNumber, !n.boolValue { return true }
        }
        return false
    }

    static func probeBridge(executablePath: String) throws -> RelayBridgeProbe {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executablePath)
        process.arguments = ["--relay-worker", "--status", "--json"]
        let stdout = Pipe()
        process.standardOutput = stdout
        process.standardError = FileHandle.nullDevice
        do {
            try process.run()
        } catch {
            throw RelaySessionError.bridgeProbe("\(error)")
        }
        let data = stdout.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let text = String(data: data, encoding: .utf8)?
            .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard process.terminationStatus == 0,
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else {
            throw RelaySessionError.bridgeProbe("rc=\(process.terminationStatus) \(text.prefix(240))")
        }
        let bridge = obj["bridge"] as? [String: Any] ?? [:]
        return RelayBridgeProbe(
            ready: jsonBool(bridge["ready"]),
            detail: bridge["detail"] as? String ?? "unknown",
            summary: summary(from: obj)
        )
    }

    static func jsonBool(_ value: Any?) -> Bool {
        if let b = value as? Bool { return b }
        if let n = value as? NSNumber { return n.boolValue }
        return false
    }

    static func summary(from obj: [String: Any]) -> String {
        let pre = obj["preflight"] as? [String: Any] ?? [:]
        let bridge = obj["bridge"] as? [String: Any] ?? [:]
        let taps = obj["taps"] as? [String: Any] ?? [:]
        let engine = obj["engine"] as? [String: Any] ?? [:]
        let force = engine["force_lock"] as? [String: Any] ?? [:]
        let safety = engine["safety"] as? [String: Any] ?? [:]
        let counters = engine["counters"] as? [String: Any] ?? [:]
        let mode = obj["mode"] as? String ?? "status"
        let detail = obj["detail"] as? String ?? "unknown"
        let remaining = (safety["confirmation_remaining_ms"] as? NSNumber)?.intValue ?? 0
        let relayed = (counters["relayed"] as? NSNumber)?.intValue ?? 0
        let denials = (counters["safety_denials"] as? NSNumber)?.intValue ?? 0
        return "mode=\(mode) detail=\(detail) "
            + "bridge=\(jsonBool(bridge["ready"])) (\(bridge["detail"] as? String ?? "?")) "
            + "taps=\(jsonBool(taps["complete"])) force=\(force["state"] as? String ?? "?") "
            + "require_confirmation=\(jsonBool(safety["require_confirmation"])) "
            + "high_risk=\(jsonBool(safety["high_risk"])) "
            + "confirm_pending=\(jsonBool(safety["confirmation_pending"])) (\(remaining)ms) "
            + "listen=\(jsonBool(pre["listen"])) post=\(jsonBool(pre["post"])) "
            + "screen=\(jsonBool(pre["screen_recording"])) ax=\(jsonBool(pre["ax_trusted"])) "
            + "relayed=\(relayed) safety_denials=\(denials)"
    }
}
