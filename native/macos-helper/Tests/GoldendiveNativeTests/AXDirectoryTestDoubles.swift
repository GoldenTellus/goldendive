import Foundation
@testable import GoldendiveNativeCore

final class FakeAXDirectoryBackend: AXDirectoryBackend {
    var windowsForPID: [pid_t: [AXDirectoryWindowSnapshot]] = [:]
    var defaultWindows: [AXDirectoryWindowSnapshot] = []
    var windowsError: HelperOpError?
    var openFolderResult = true
    var openFolderError: HelperOpError?
    var openFolderCalls: [(row: AXDirectoryRawRow, gesture: AXDirectoryGesture, pid: pid_t)] = []
    var activateResult = true
    var activateError: HelperOpError?
    var activateSetsFrontmost = false
    var activateCalls: [pid_t] = []
    var frontmost: pid_t?
    var frontmostSequence: [pid_t?] = []
    var pauseCalls: [Int] = []
    var onPause: (() -> Void)?

    func windows(pid: pid_t, app: String) throws -> [AXDirectoryWindowSnapshot] {
        if let windowsError { throw windowsError }
        return windowsForPID[pid] ?? defaultWindows
    }

    func openFolder(
        row: AXDirectoryRawRow, gesture: AXDirectoryGesture, pid: pid_t
    ) throws -> Bool {
        openFolderCalls.append((row, gesture, pid))
        if let openFolderError { throw openFolderError }
        return openFolderResult
    }

    func activateApp(pid: pid_t) throws -> Bool {
        activateCalls.append(pid)
        if let activateError { throw activateError }
        if activateSetsFrontmost { frontmost = pid }
        return activateResult
    }

    func frontmostPID() -> pid_t? {
        if !frontmostSequence.isEmpty { return frontmostSequence.removeFirst() }
        return frontmost
    }

    func pause(milliseconds: Int) {
        pauseCalls.append(milliseconds)
        onPause?()
    }
}

final class StubLocalPathProbe: AXLocalPathProbing {
    var infos: [String: AXLocalPathInfo] = [:]
    var defaultInfo = AXLocalPathInfo(scope: .missing)

    func inspect(_ path: String) -> AXLocalPathInfo {
        infos[path] ?? defaultInfo
    }

    func setLocal(_ path: String, directory: Bool = true) {
        infos[path] = AXLocalPathInfo(
            scope: .local, exists: true, isDirectory: directory, isFile: !directory
        )
    }

    func setScope(_ path: String, _ scope: AXDirectoryPathScope) {
        infos[path] = AXLocalPathInfo(
            scope: scope, exists: true,
            isDirectory: scope == .local, isFile: scope != .local
        )
    }
}

final class MapAXResolver: AXAppResolving {
    var results: [String: AXAppResolution] = [:]

    func resolve(query: String) -> AXAppResolution {
        results[query] ?? .notFound
    }
}

/// Deterministic manual clock for expiry/budget tests.
final class FakeClock {
    var current: Date
    var step: TimeInterval

    init(start: Date = Date(timeIntervalSince1970: 1_700_000_000), step: TimeInterval = 0) {
        self.current = start
        self.step = step
    }

    func read() -> Date {
        let value = current
        current = current.addingTimeInterval(step)
        return value
    }

    func advance(_ seconds: TimeInterval) {
        current = current.addingTimeInterval(seconds)
    }

    var now: Date { current }
}

func directoryFixture(
    windows: [AXDirectoryWindowSnapshot],
    probe: StubLocalPathProbe = StubLocalPathProbe(),
    clock: FakeClock = FakeClock(),
    ttl: TimeInterval = 45,
    accessibility: Bool = true
) -> (
    HelperSession, StubRunningApps, FakeAXDirectoryBackend, StubLocalPathProbe,
    AXAuthCardRegistry, MapAXResolver
) {
    let apps = StubRunningApps()
    let resolver = MapAXResolver()
    let finder = AXResolvedApp(pid: 500, name: "Finder", bundleID: "com.apple.finder")
    resolver.results["Finder"] = .found(finder)
    resolver.results["com.apple.finder"] = .found(finder)
    apps.resolutions["Finder"] = .found(finder)
    let backend = FakeAXDirectoryBackend()
    backend.defaultWindows = windows
    let authCards = AXAuthCardRegistry()
    let service = AXQueryService(
        resolver: resolver, reader: StubAXReader(.success(AXReadResult(root: nil, windowTitle: nil, windowFrame: nil))),
        directoryBackend: backend, localPathProbe: probe, authCards: authCards,
        directoryState: AXDirectoryState(ttl: ttl, now: { clock.read() })
    )
    let session = opTestSession(
        apps: apps, axService: service, accessibility: accessibility
    )
    return (session, apps, backend, probe, authCards, resolver)
}

func dirReply(_ session: inout HelperSession, _ line: String) -> [String: Any] {
    jsonObject(outcomeReply(handleLine(&session, line))!)
}

func localWindow(
    id: UInt32 = 7, title: String = "Documents",
    path: String = "/Users/demo/Documents",
    frame: AXFrame = AXFrame(x: 0, y: 0, width: 800, height: 600),
    rows: [AXDirectoryRawRow]
) -> AXDirectoryWindowSnapshot {
    AXDirectoryWindowSnapshot(
        id: id, title: title, path: path, frame: frame, rows: rows
    )
}

func localProbe(for window: AXDirectoryWindowSnapshot, extra: [String] = []) -> StubLocalPathProbe {
    let probe = StubLocalPathProbe()
    if let path = window.path { probe.setLocal(path) }
    for row in window.rows where !row.secure {
        let path = row.path ?? (window.path.map {
            AXLocalPath.join(directory: $0, name: row.name)
        } ?? "")
        if !path.isEmpty { probe.setLocal(path, directory: row.kind == "folder") }
    }
    for path in extra { probe.setLocal(path) }
    return probe
}
