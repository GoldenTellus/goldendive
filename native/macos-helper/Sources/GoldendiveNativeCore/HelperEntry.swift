import Foundation

private func writeHelperDiagnostic(_ message: String) {
    guard let data = "goldendive-native: \(message)\n".data(using: .utf8) else { return }
    _ = try? FileHandle.standardError.write(contentsOf: data)
}

private func runStdioHelperLoop(auth: HelperAuth) -> Never {
    if auth.isRequired {
        writeHelperDiagnostic("starting pid=\(getpid()) version=\(helperVersion) auth_required=true")
    } else {
        writeHelperDiagnostic(
            "starting pid=\(getpid()) version=\(helperVersion) auth_required=false "
                + "(development mode: GOLDENDIVE_HELPER_TOKEN is not set; stdio is local-only)"
        )
    }

    let reader = LineReader(handle: .standardInput)
    reader.onError = { writeHelperDiagnostic($0) }
    let writer = LineWriter(handle: .standardOutput, onError: { writeHelperDiagnostic($0) })
    var session = HelperSession(auth: auth)

    func emit(_ reply: Reply) -> Bool {
        writer.writeLine(reply.encodedLine())
    }

    var shouldExit = false
    while !shouldExit, let event = reader.next() {
        let outcome: SessionOutcome?
        switch event {
        case .line(let data):
            outcome = session.handleLine(data)
        case .oversized:
            outcome = session.handleOversizedLine()
        }
        guard let outcome else { continue }
        switch outcome {
        case .reply(let reply):
            if !emit(reply) { exit(1) }
        case .shutdown(let reply):
            _ = emit(reply)
            shouldExit = true
        }
    }
    exit(reader.failed ? 1 : 0)
}

/// Runs the helper JSONL loop on stdin/stdout by default, or serves it over the
/// owner-only AF_UNIX socket when `--socket [PATH]` / `--serve-socket PATH` is
/// present, then exits the process.
///
/// Both the standalone `GoldendiveNative` executable and `Goldendive --helper`
/// (via `runHelperEntry()`) use this entry point. Default stdio behavior and its
/// diagnostics are unchanged when no socket flag is given.
public func runHelperEntry(
    arguments: [String] = Array(CommandLine.arguments.dropFirst())
) -> Never {
    // A closed pipe/socket must produce a handled write failure, not a signal death.
    signal(SIGPIPE, SIG_IGN)

    let auth = HelperAuth.fromEnvironment()
    do {
        switch try HelperLaunch.parse(arguments: arguments) {
        case .stdio:
            runStdioHelperLoop(auth: auth)
        case .socket(let path):
            if auth.isRequired {
                writeHelperDiagnostic(
                    "starting socket pid=\(getpid()) version=\(helperVersion) "
                        + "path=\(path) auth_required=true"
                )
            } else {
                writeHelperDiagnostic(
                    "starting socket pid=\(getpid()) version=\(helperVersion) "
                        + "path=\(path) auth_required=false "
                        + "(development mode: GOLDENDIVE_HELPER_TOKEN is not set)"
                )
            }
            let session = HelperSession(auth: auth)
            let server = HelperSocketServer(
                socketPath: path,
                session: session,
                diagnostics: { writeHelperDiagnostic($0) }
            )
            exit(server.run())
        }
    } catch {
        let description: String
        if let localized = error as? LocalizedError, let message = localized.errorDescription {
            description = message
        } else {
            description = String(describing: error)
        }
        writeHelperDiagnostic("invalid helper arguments: \(description)")
        exit(2)
    }
}
