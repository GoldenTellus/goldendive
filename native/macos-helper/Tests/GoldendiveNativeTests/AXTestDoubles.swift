import Foundation
@testable import GoldendiveNativeCore

final class StubAXResolver: AXAppResolving {
    var result: AXAppResolution
    var calls = 0
    var queries: [String] = []

    init(_ result: AXAppResolution) {
        self.result = result
    }

    func resolve(query: String) -> AXAppResolution {
        calls += 1
        queries.append(query)
        return result
    }
}

final class StubAXReader: AXTreeReading {
    var result: Result<AXReadResult, AXReadError>
    var calls = 0
    var lastPID: pid_t?
    var lastLimits: AXTreeLimits?

    init(_ result: Result<AXReadResult, AXReadError>) {
        self.result = result
    }

    func read(pid: pid_t, limits: AXTreeLimits) throws -> AXReadResult {
        calls += 1
        lastPID = pid
        lastLimits = limits
        return try result.get()
    }
}
