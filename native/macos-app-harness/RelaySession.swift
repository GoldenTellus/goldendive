import ApplicationServices
import CoreGraphics
import Darwin
import Foundation
import GoldendiveNativeCore

final class RelayLiveSession {
    enum Phase: Equatable {
        case stopped
        case starting
        case running
        case stopping
        case blocked
    }

    private(set) var phase: Phase = .stopped
    private(set) var paths: RelayPaths?
    private(set) var process: Process?
    private var stdoutPipe: Pipe?
    private var stderrPipe: Pipe?
    private var generation = 0
    private var desiredStopMessage: String?
    private var desiredStopBlocked = false
    private var stopCompletion: (() -> Void)?
    private var statusPollInFlight = false

    /// All callbacks are invoked on the main queue.
    var onPhaseChange: ((Phase, String) -> Void)?
    var onStatus: ((RelayControlReply) -> Void)?
    var onStatusError: ((String) -> Void)?

    var isRunning: Bool { process?.isRunning ?? false }
    var pid: Int32? { process?.processIdentifier }


    // MARK: - Lifecycle

    func start(executablePath: String, paths: RelayPaths, highRisk: Bool) throws {
        if let existing = process, existing.isRunning {
            throw RelaySessionError.launch("worker is already running")
        }
        cleanupProcessState()
        generation += 1
        let gen = generation
        self.paths = paths

        let worker = Process()
        worker.executableURL = URL(fileURLWithPath: executablePath)
        var args = [
            "--relay-worker", "--run", "--json", "--whitelist-self",
            "--audit", paths.auditFile,
            "--control-socket", paths.controlSocket,
        ]
        if highRisk { args.append("--high-risk") }
        worker.arguments = args
        let outPipe = Pipe()
        let errPipe = Pipe()
        worker.standardOutput = outPipe
        worker.standardError = errPipe
        stdoutPipe = outPipe
        stderrPipe = errPipe
        process = worker
        worker.terminationHandler = { [weak self] proc in
            let outData = outPipe.fileHandleForReading.readDataToEndOfFile()
            let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
            let out = String(data: outData, encoding: .utf8) ?? ""
            let err = String(data: errData, encoding: .utf8) ?? ""
            DispatchQueue.main.async {
                self?.handleTermination(
                    process: proc,
                    generation: gen,
                    status: proc.terminationStatus,
                    stdout: out,
                    stderr: err
                )
            }
        }
        do {
            try worker.run()
        } catch {
            cleanupProcessState()
            throw RelaySessionError.launch("\(error)")
        }
        phase = .starting
        desiredStopMessage = nil
        desiredStopBlocked = false
        onPhaseChange?(.starting, "Starting live relay worker (pid \(worker.processIdentifier))...")
    }

    func stop(reason: String, blocked: Bool, completion: (() -> Void)? = nil) {
        guard let worker = process, worker.isRunning else {
            let next: Phase = blocked ? .blocked : .stopped
            phase = next
            generation += 1
            desiredStopMessage = nil
            desiredStopBlocked = false
            stopCompletion = nil
            cleanupProcessState()
            onPhaseChange?(next, reason)
            completion?()
            return
        }
        desiredStopMessage = reason
        desiredStopBlocked = blocked
        stopCompletion = completion
        phase = blocked ? .blocked : .stopping
        let headline = blocked
            ? "BLOCKED: \(reason) — disarming and stopping live relay..."
            : "Stopping live relay — disarming worker..."
        onPhaseChange?(phase, headline)
        let socket = paths?.controlSocket ?? ""
        let gen = generation
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            if !socket.isEmpty {
                _ = try? RelayControlClient.request(socketPath: socket, command: "disarm", timeout: 0.4)
                _ = try? RelayControlClient.request(socketPath: socket, command: "quit", timeout: 0.4)
            }
            let quitDeadline = Date().addingTimeInterval(1.5)
            while worker.isRunning && Date() < quitDeadline { usleep(50_000) }
            if worker.isRunning { worker.terminate() }
            let termDeadline = Date().addingTimeInterval(1.0)
            while worker.isRunning && Date() < termDeadline { usleep(50_000) }
            if worker.isRunning { kill(worker.processIdentifier, SIGKILL) }
            usleep(150_000)
            DispatchQueue.main.async {
                guard let self, self.generation == gen, self.process === worker else { return }
                if !worker.isRunning {
                    self.handleTermination(
                        process: worker,
                        generation: gen,
                        status: worker.terminationStatus,
                        stdout: "",
                        stderr: "terminate fallback"
                    )
                }
            }
        }
    }

    /// Best-effort synchronous shutdown for applicationWillTerminate. Cap the
    /// wait so quitting the app is never blocked for long.
    func shutdownSync() {
        generation += 1
        desiredStopMessage = "Application terminating"
        desiredStopBlocked = false
        if let worker = process, worker.isRunning {
            if let socket = paths?.controlSocket {
                _ = try? RelayControlClient.request(socketPath: socket, command: "disarm", timeout: 0.25)
                _ = try? RelayControlClient.request(socketPath: socket, command: "quit", timeout: 0.25)
            }
            let deadline = Date().addingTimeInterval(0.6)
            while worker.isRunning && Date() < deadline { usleep(50_000) }
            if worker.isRunning { worker.terminate() }
            let termDeadline = Date().addingTimeInterval(0.5)
            while worker.isRunning && Date() < termDeadline { usleep(50_000) }
            if worker.isRunning { kill(worker.processIdentifier, SIGKILL) }
            usleep(100_000)
        }
        cleanupProcessState()
        phase = .stopped
    }

    func sendControl(
        _ command: String,
        completion: @escaping (RelayControlReply?, String?) -> Void
    ) {
        guard let socket = paths?.controlSocket,
              let worker = process, worker.isRunning else {
            completion(nil, RelaySessionError.notRunning.localizedDescription)
            return
        }
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                let reply = try RelayControlClient.request(socketPath: socket, command: command, timeout: 2.0)
                DispatchQueue.main.async { completion(reply, nil) }
            } catch {
                let message = error.localizedDescription
                DispatchQueue.main.async { completion(nil, message) }
            }
        }
    }

    func pollStatus() {
        guard phase == .running || phase == .starting, !statusPollInFlight,
              let worker = process, worker.isRunning else { return }
        statusPollInFlight = true
        sendControl("status") { [weak self] reply, error in
            guard let self else { return }
            self.statusPollInFlight = false
            if let reply {
                self.onStatus?(reply)
            } else if let error, self.phase == .running {
                self.onStatusError?(error)
            }
        }
    }

    func markRunningIfNeeded() {
        if phase == .starting {
            phase = .running
        }
    }

    private func handleTermination(
        process worker: Process,
        generation gen: Int,
        status: Int32,
        stdout: String,
        stderr: String
    ) {
        guard gen == generation, process === worker else { return }
        let plannedMessage = desiredStopMessage
        let wasBlocked = desiredStopBlocked
        let completion = stopCompletion
        cleanupProcessState()
        stopCompletion = nil
        desiredStopMessage = nil
        desiredStopBlocked = false

        let errorText = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
        if let plannedMessage {
            let nextPhase: Phase = wasBlocked ? .blocked : .stopped
            phase = nextPhase
            var message = plannedMessage
            if status != 0 { message += " (worker exit rc=\(status))" }
            onPhaseChange?(nextPhase, message)
        } else {
            phase = .stopped
            var detail = errorText
            if detail.isEmpty, let error = finalError(stdout: stdout) { detail = error }
            let suffix = detail.isEmpty ? "" : ": \(detail)"
            onPhaseChange?(.stopped, "Live relay stopped unexpectedly (rc=\(status))\(suffix)")
        }
        completion?()
    }

    private func finalError(stdout: String) -> String? {
        guard let line = stdout.split(separator: "\n").last,
              let data = String(line).data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return nil }
        return obj["error"] as? String
    }

    private func cleanupProcessState() {
        process = nil
        stdoutPipe = nil
        stderrPipe = nil
        statusPollInFlight = false
    }
}
