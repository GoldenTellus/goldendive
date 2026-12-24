import Foundation
import GoldendiveNativeCore

// A closed stdout pipe must produce a handled write failure, not a signal death.
signal(SIGPIPE, SIG_IGN)

func writeDiagnostic(_ message: String) {
    guard let data = "goldendive-native: \(message)\n".data(using: .utf8) else { return }
    _ = try? FileHandle.standardError.write(contentsOf: data)
}

let auth = HelperAuth.fromEnvironment()
if auth.isRequired {
    writeDiagnostic("starting pid=\(getpid()) version=\(helperVersion) auth_required=true")
} else {
    writeDiagnostic(
        "starting pid=\(getpid()) version=\(helperVersion) auth_required=false "
            + "(development mode: GOLDENDIVE_HELPER_TOKEN is not set; stdio is local-only)"
    )
}

let reader = LineReader(handle: .standardInput)
reader.onError = { writeDiagnostic($0) }
let writer = LineWriter(handle: .standardOutput, onError: { writeDiagnostic($0) })
var session = HelperSession(auth: auth)

@MainActor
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
