import Darwin
import Foundation
import XCTest
@testable import GoldendiveNativeCore

final class SocketDiagnosticLog: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [String] = []

    func append(_ message: String) {
        lock.lock()
        entries.append(message)
        lock.unlock()
    }

    var messages: [String] {
        lock.lock()
        defer { lock.unlock() }
        return entries
    }

    var joined: String {
        messages.joined(separator: "\n")
    }
}

final class SocketExitBox: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: Int32?

    func set(_ code: Int32) {
        lock.lock()
        stored = code
        lock.unlock()
    }

    var value: Int32? {
        lock.lock()
        defer { lock.unlock() }
        return stored
    }
}

private struct ServerHandle {
    let box: SocketExitBox
    let group: DispatchGroup
    let diagnostics: SocketDiagnosticLog
}

private final class SocketTestClient {
    let fd: Int32
    private var readBuffer: [UInt8] = []
    private var closed = false
    private(set) var lastRawLine = ""

    init(path: String, timeout: TimeInterval = 2.0) throws {
        let descriptor = socket(AF_UNIX, SOCK_STREAM, 0)
        guard descriptor >= 0 else {
            throw NSError(domain: "socket errno \(errno)", code: Int(errno))
        }
        var tv = timeval(
            tv_sec: Int(timeout),
            tv_usec: Int32((timeout - floor(timeout)) * 1_000_000)
        )
        let tvSize = socklen_t(MemoryLayout<timeval>.size)
        setsockopt(descriptor, SOL_SOCKET, SO_RCVTIMEO, &tv, tvSize)
        setsockopt(descriptor, SOL_SOCKET, SO_SNDTIMEO, &tv, tvSize)

        var address = sockaddr_un()
        address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        address.sun_family = sa_family_t(AF_UNIX)
        let pathBytes = Array(path.utf8CString)
        withUnsafeMutableBytes(of: &address.sun_path) { raw in
            pathBytes.withUnsafeBytes { source in
                raw.baseAddress?.copyMemory(from: source.baseAddress!, byteCount: pathBytes.count)
            }
        }
        let connectResult = withUnsafePointer(to: &address) { pointer -> Int32 in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockaddrPointer in
                Darwin.connect(
                    descriptor,
                    sockaddrPointer,
                    socklen_t(MemoryLayout<sockaddr_un>.size)
                )
            }
        }
        guard connectResult == 0 else {
            let code = errno
            _ = Darwin.close(descriptor)
            throw NSError(domain: "connect errno \(code)", code: Int(code))
        }
        self.fd = descriptor
    }

    deinit {
        close()
    }

    func close() {
        guard !closed else { return }
        closed = true
        _ = Darwin.close(fd)
    }

    func send(_ line: String) throws {
        try send(Data(line.utf8))
    }

    func send(_ data: Data) throws {
        let bytes = [UInt8](data)
        var sent = 0
        while sent < bytes.count {
            let written = bytes.withUnsafeBytes { raw -> Int in
                Darwin.send(fd, raw.baseAddress!.advanced(by: sent), bytes.count - sent, 0)
            }
            if written > 0 {
                sent += written
            } else if written < 0 && errno == EINTR {
                continue
            } else if written < 0 && (errno == EAGAIN || errno == EWOULDBLOCK) {
                usleep(1_000)
                continue
            } else {
                throw NSError(domain: "send errno \(errno)", code: Int(errno))
            }
        }
    }

    func shutdownWrite() {
        _ = Darwin.shutdown(fd, SHUT_WR)
    }

    func readLine() throws -> String? {
        while true {
            if let newline = readBuffer.firstIndex(of: 0x0A) {
                let lineBytes = Array(readBuffer[..<newline])
                readBuffer.removeFirst(newline + 1)
                let line = String(bytes: lineBytes, encoding: .utf8) ?? ""
                lastRawLine = line
                return line
            }
            var chunk = [UInt8](repeating: 0, count: 4096)
            let received = Darwin.recv(fd, &chunk, chunk.count, 0)
            if received > 0 {
                readBuffer.append(contentsOf: chunk[0..<received])
            } else if received == 0 {
                if readBuffer.isEmpty { return nil }
                let line = String(bytes: readBuffer, encoding: .utf8) ?? ""
                readBuffer.removeAll()
                lastRawLine = line
                return line
            } else if errno == EINTR {
                continue
            } else if errno == EAGAIN || errno == EWOULDBLOCK {
                throw NSError(domain: "read timeout", code: Int(errno))
            } else {
                throw NSError(domain: "recv errno \(errno)", code: Int(errno))
            }
        }
    }

    func readObject() throws -> [String: Any] {
        guard let line = try readLine() else {
            throw NSError(domain: "unexpected EOF", code: 1)
        }
        let data = Data(line.utf8)
        guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw NSError(domain: "reply is not a JSON object", code: 1)
        }
        return object
    }
}

private func makeSocketTempDir(_ label: String) -> String {
    let dir = "/tmp/gdhs-\(label)-\(UUID().uuidString.prefix(8))"
    try? FileManager.default.removeItem(atPath: dir)
    try! FileManager.default.createDirectory(
        atPath: dir,
        withIntermediateDirectories: true,
        attributes: [.posixPermissions: 0o700]
    )
    _ = chmod(dir, 0o700)
    return dir
}

private func removeTempDir(_ dir: String) {
    try? FileManager.default.removeItem(atPath: dir)
}

private func modeOf(_ path: String) -> mode_t? {
    var info = stat()
    guard lstat(path, &info) == 0 else { return nil }
    return info.st_mode & 0o777
}

private func kindOf(_ path: String) -> mode_t? {
    var info = stat()
    guard lstat(path, &info) == 0 else { return nil }
    return info.st_mode & S_IFMT
}

private func makeUnixSocket(at path: String, mode: mode_t = 0o600, listen: Bool = false) throws -> Int32 {
    let descriptor = socket(AF_UNIX, SOCK_STREAM, 0)
    guard descriptor >= 0 else {
        throw NSError(domain: "socket errno \(errno)", code: Int(errno))
    }
    var address = sockaddr_un()
    address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
    address.sun_family = sa_family_t(AF_UNIX)
    let pathBytes = Array(path.utf8CString)
    withUnsafeMutableBytes(of: &address.sun_path) { raw in
        pathBytes.withUnsafeBytes { source in
            raw.baseAddress?.copyMemory(from: source.baseAddress!, byteCount: pathBytes.count)
        }
    }
    let previousMask = umask(0o077)
    let bindResult = withUnsafePointer(to: &address) { pointer -> Int32 in
        pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockaddrPointer in
            Darwin.bind(descriptor, sockaddrPointer, socklen_t(MemoryLayout<sockaddr_un>.size))
        }
    }
    umask(previousMask)
    guard bindResult == 0 else {
        let code = errno
        _ = Darwin.close(descriptor)
        throw NSError(domain: "bind errno \(code)", code: Int(code))
    }
    guard chmod(path, mode) == 0 else {
        let code = errno
        _ = Darwin.close(descriptor)
        throw NSError(domain: "chmod errno \(code)", code: Int(code))
    }
    if listen {
        guard Darwin.listen(descriptor, 1) == 0 else {
            let code = errno
            _ = Darwin.close(descriptor)
            throw NSError(domain: "listen errno \(code)", code: Int(code))
        }
    }
    return descriptor
}

private func makeServer(
    socketPath: String,
    token: String? = "socket-test-token",
    maxClients: Int = HelperSocketServer.defaultMaxClients
) -> (HelperSocketServer, SocketDiagnosticLog) {
    let diagnostics = SocketDiagnosticLog()
    let session = makeSession(token: token)
    let server = HelperSocketServer(
        socketPath: socketPath,
        session: session,
        maxClients: maxClients,
        handleSignals: false,
        diagnostics: { diagnostics.append($0) }
    )
    return (server, diagnostics)
}

private func launchServer(_ server: HelperSocketServer, diagnostics: SocketDiagnosticLog) -> ServerHandle {
    let box = SocketExitBox()
    let group = DispatchGroup()
    group.enter()
    DispatchQueue.global(qos: .userInitiated).async {
        let code = server.run()
        box.set(code)
        group.leave()
    }
    return ServerHandle(box: box, group: group, diagnostics: diagnostics)
}

private func connectWhenReady(
    path: String,
    handle: ServerHandle,
    timeout: TimeInterval = 4.0
) throws -> SocketTestClient {
    let deadline = Date().addingTimeInterval(timeout)
    var lastError: Error?
    while Date() < deadline {
        if let code = handle.box.value {
            throw NSError(domain: "server exited early with code \(code)", code: Int(code))
        }
        do {
            return try SocketTestClient(path: path)
        } catch {
            lastError = error
            usleep(20_000)
        }
    }
    throw lastError ?? NSError(domain: "connect timeout", code: 1)
}

private func waitForExit(
    _ handle: ServerHandle,
    timeout: TimeInterval = 5.0,
    file: StaticString = #filePath,
    line: UInt = #line
) -> Int32 {
    let result = handle.group.wait(timeout: .now() + timeout)
    XCTAssertTrue(result == .success, "server did not exit in time", file: file, line: line)
    return handle.box.value ?? -1
}

final class HelperSocketServerTests: XCTestCase {
    // MARK: launch parsing

    func testLaunchParserModesAndDefaults() throws {
        XCTAssertEqual(try HelperLaunch.parse(arguments: [], environment: [:]), .stdio)
        XCTAssertEqual(try HelperLaunch.parse(arguments: ["--helper"], environment: [:]), .stdio)
        XCTAssertEqual(
            HelperLaunch.defaultSocketPath(home: "/Users/alice"),
            "/Users/alice/.local/state/goldendive/native.sock"
        )
        XCTAssertEqual(
            try HelperLaunch.parse(
                arguments: ["--helper", "--socket"],
                environment: ["HOME": "/Users/alice"]
            ),
            .socket(path: "/Users/alice/.local/state/goldendive/native.sock")
        )
        XCTAssertEqual(
            try HelperLaunch.parse(
                arguments: ["--socket", "--helper"],
                environment: ["HOME": "/Users/alice"]
            ),
            .socket(path: "/Users/alice/.local/state/goldendive/native.sock")
        )
        XCTAssertEqual(
            try HelperLaunch.parse(arguments: ["--socket", "/tmp/a.sock"], environment: [:])
                ,
            .socket(path: "/tmp/a.sock")
        )
        XCTAssertEqual(
            try HelperLaunch.parse(arguments: ["--socket=/tmp/b.sock"], environment: [:]),
            .socket(path: "/tmp/b.sock")
        )
        XCTAssertEqual(
            try HelperLaunch.parse(arguments: ["--serve-socket", "/tmp/c.sock"], environment: [:]),
            .socket(path: "/tmp/c.sock")
        )
        XCTAssertEqual(
            try HelperLaunch.parse(arguments: ["--serve-socket=/tmp/d.sock"], environment: [:]),
            .socket(path: "/tmp/d.sock")
        )

        XCTAssertThrowsError(try HelperLaunch.parse(arguments: ["--serve-socket"], environment: [:]))
        XCTAssertThrowsError(
            try HelperLaunch.parse(
                arguments: ["--serve-socket", "--helper"],
                environment: ["HOME": "/Users/alice"]
            )
        )
        XCTAssertThrowsError(try HelperLaunch.parse(arguments: ["--socket="], environment: [:]))
        XCTAssertThrowsError(try HelperLaunch.parse(arguments: ["--serve-socket="], environment: [:]))
        XCTAssertThrowsError(
            try HelperLaunch.parse(
                arguments: ["--socket", "/tmp/a.sock", "--socket", "/tmp/b.sock"],
                environment: [:]
            )
        )
        XCTAssertThrowsError(try HelperLaunch.parse(arguments: ["--socket"], environment: [:]))
    }

    // MARK: path preparation

    func testPathValidationRejectsUnsafePaths() throws {
        let badPaths = [
            "",
            "relative.sock",
            "/",
            "/tmp/",
            "/tmp/../native.sock",
            "/tmp/./native.sock",
            "/tmp//native.sock",
            "/tmp/a\u{0}b.sock",
            "/" + String(repeating: "a", count: 103)
        ]
        for path in badPaths {
            XCTAssertThrowsError(try HelperSocketPathPrep.validate(path), "expected rejection for \(path)")
        }
        let maxLength = "/" + String(repeating: "a", count: 102)
        XCTAssertEqual(maxLength.utf8.count, HelperSocketPathPrep.maxUnixSocketPathBytes)
        XCTAssertNoThrow(try HelperSocketPathPrep.validate(maxLength))
    }

    func testPathPrepCreatesPrivateParentAndRejectsSymlinksAndNonSockets() throws {
        let dir = makeSocketTempDir("prep")
        defer { removeTempDir(dir) }

        let nested = dir + "/a/b"
        let socketPath = nested + "/native.sock"
        let prepared = try HelperSocketPathPrep.prepare(socketPath: socketPath)
        XCTAssertEqual(prepared.socketPath, socketPath)
        XCTAssertEqual(prepared.parentPath, nested)
        XCTAssertEqual(modeOf(nested), 0o700)
        XCTAssertEqual(modeOf(dir + "/a"), 0o700)

        // An existing owned parent directory is tightened to 0700.
        let looseParent = dir + "/loose-parent"
        try FileManager.default.createDirectory(atPath: looseParent, withIntermediateDirectories: false)
        _ = chmod(looseParent, 0o755)
        _ = try HelperSocketPathPrep.prepare(socketPath: looseParent + "/native.sock")
        XCTAssertEqual(modeOf(looseParent), 0o700)

        // Symlinked parent is rejected and left alone.
        let realParent = dir + "/real-parent"
        try FileManager.default.createDirectory(atPath: realParent, withIntermediateDirectories: false)
        _ = chmod(realParent, 0o700)
        let linkParent = dir + "/link-parent"
        XCTAssertEqual(symlink(realParent, linkParent), 0)
        XCTAssertThrowsError(
            try HelperSocketPathPrep.prepare(socketPath: linkParent + "/native.sock")
        )
        XCTAssertEqual(kindOf(linkParent), S_IFLNK)
        XCTAssertFalse(FileManager.default.fileExists(atPath: realParent + "/native.sock"))

        // Regular file as parent is rejected.
        let fileParent = dir + "/file-parent"
        XCTAssertTrue(FileManager.default.createFile(atPath: fileParent, contents: Data("x".utf8)))
        XCTAssertThrowsError(
            try HelperSocketPathPrep.prepare(socketPath: fileParent + "/native.sock")
        )

        // Existing symlink or regular file at the socket path is rejected, never removed.
        let target = dir + "/target"
        XCTAssertTrue(FileManager.default.createFile(atPath: target, contents: Data("x".utf8)))
        let socketLink = dir + "/socket-link.sock"
        XCTAssertEqual(symlink(target, socketLink), 0)
        XCTAssertThrowsError(try HelperSocketPathPrep.prepare(socketPath: socketLink))
        XCTAssertEqual(kindOf(socketLink), S_IFLNK)
        XCTAssertTrue(FileManager.default.fileExists(atPath: target))

        let regular = dir + "/regular.sock"
        XCTAssertTrue(FileManager.default.createFile(atPath: regular, contents: Data("x".utf8)))
        XCTAssertThrowsError(try HelperSocketPathPrep.prepare(socketPath: regular))
        XCTAssertEqual(modeOf(regular), 0o644)
    }

    // MARK: server behavior

    func testSocketServerAuthHealthTokenIsolationAndShutdown() throws {
        let dir = makeSocketTempDir("auth")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let token = "socket-secret-token"
        let (server, diagnostics) = makeServer(socketPath: socketPath, token: token)
        let handle = launchServer(server, diagnostics: diagnostics)
        let client = try connectWhenReady(path: socketPath, handle: handle)

        XCTAssertEqual(modeOf(socketPath), 0o600)
        XCTAssertEqual(modeOf(dir), 0o700)

        try client.send(#"{"id":1,"op":"health"}"# + "\n")
        let missing = try client.readObject()
        XCTAssertEqual(missing["id"] as? Int, 1)
        XCTAssertEqual(missing["ok"] as? Bool, false)
        XCTAssertEqual(missing["code"] as? String, "auth_failed")

        try client.send(#"{"id":2,"op":"ping","auth":"wrong-token"}"# + "\n")
        let wrong = try client.readObject()
        XCTAssertEqual(wrong["id"] as? Int, 2)
        XCTAssertEqual(wrong["ok"] as? Bool, false)
        XCTAssertEqual(wrong["code"] as? String, "auth_failed")

        try client.send(#"{"id":3,"op":"ping","auth":"socket-secret-token"}"# + "\n")
        let ping = try client.readObject()
        XCTAssertEqual(ping["id"] as? Int, 3)
        XCTAssertEqual(ping["ok"] as? Bool, true)
        XCTAssertEqual(ping["pong"] as? Bool, true)
        XCTAssertEqual(ping["auth_required"] as? Bool, true)
        XCTAssertEqual(ping["version"] as? String, "test-version")
        XCTAssertFalse(client.lastRawLine.contains(token))

        try client.send(#"{"id":4,"op":"health","auth":"socket-secret-token"}"# + "\n")
        let health = try client.readObject()
        XCTAssertEqual(health["id"] as? Int, 4)
        XCTAssertEqual(health["ok"] as? Bool, true)
        XCTAssertEqual(health["pid"] as? Int, 4242)

        try client.send(#"{"id":5,"op":"shutdown","auth":"socket-secret-token"}"# + "\n")
        let shutdown = try client.readObject()
        XCTAssertEqual(shutdown["id"] as? Int, 5)
        XCTAssertEqual(shutdown["ok"] as? Bool, true)
        XCTAssertEqual(shutdown["shutdown"] as? Bool, true)
        XCTAssertEqual(waitForExit(handle), 0)

        XCTAssertNil(try client.readLine())
        XCTAssertFalse(FileManager.default.fileExists(atPath: socketPath))
        XCTAssertEqual(modeOf(socketPath + ".lock"), 0o600)
        XCTAssertFalse(diagnostics.joined.contains(token))
        XCTAssertFalse(diagnostics.joined.contains("wrong-token"))
        XCTAssertTrue(diagnostics.joined.contains("socket stopped reason=shutdown"))
    }

    func testSocketServerRejectsMissingToken() throws {
        let dir = makeSocketTempDir("noauth")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let (server, diagnostics) = makeServer(socketPath: socketPath, token: nil)
        let handle = launchServer(server, diagnostics: diagnostics)

        XCTAssertEqual(waitForExit(handle), 1)
        XCTAssertFalse(FileManager.default.fileExists(atPath: socketPath))
        XCTAssertTrue(diagnostics.joined.contains("socket mode requires GOLDENDIVE_HELPER_TOKEN"))
    }

    func testSocketServerAuthFailureCountersAndReset() throws {
        let dir = makeSocketTempDir("reset")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let token = "reset-token"
        let (server, diagnostics) = makeServer(socketPath: socketPath, token: token)
        let handle = launchServer(server, diagnostics: diagnostics)
        let client = try connectWhenReady(path: socketPath, handle: handle)

        for id in 1...3 {
            try client.send(#"{"id":\#(id),"op":"ping","auth":"bad"}"# + "\n")
            let reply = try client.readObject()
            XCTAssertEqual(reply["code"] as? String, "auth_failed")
        }
        try client.send(#"{"id":4,"op":"reset","auth":"reset-token"}"# + "\n")
        let reset = try client.readObject()
        XCTAssertEqual(reset["ok"] as? Bool, true)
        XCTAssertEqual(reset["cleared_requests"] as? Int, 3)
        XCTAssertEqual(reset["cleared_auth_failures"] as? Int, 3)
        XCTAssertEqual(reset["reset_count"] as? Int, 1)

        try client.send(#"{"id":5,"op":"shutdown","auth":"reset-token"}"# + "\n")
        _ = try client.readObject()
        XCTAssertEqual(waitForExit(handle), 0)
    }

    func testSocketServerOversizedLineRecoversAndBlankLinesIgnored() throws {
        let dir = makeSocketTempDir("oversized")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let (server, diagnostics) = makeServer(socketPath: socketPath)
        let handle = launchServer(server, diagnostics: diagnostics)
        let client = try connectWhenReady(path: socketPath, handle: handle)

        try client.send("\n   \n")
        let oversized = Data(repeating: UInt8(ascii: "a"), count: helperMaxLineBytes + 16) + Data("\n".utf8)
        try client.send(oversized)
        let reply = try client.readObject()
        XCTAssertEqual(reply["id"] as? Int, 0)
        XCTAssertEqual(reply["ok"] as? Bool, false)
        XCTAssertEqual(reply["code"] as? String, "invalid_args")
        XCTAssertTrue((reply["error"] as? String)?.contains("exceeds") == true)

        try client.send(#"{"id":9,"op":"ping","auth":"socket-test-token"}"# + "\n")
        let ping = try client.readObject()
        XCTAssertEqual(ping["id"] as? Int, 9)
        XCTAssertEqual(ping["ok"] as? Bool, true)
        XCTAssertEqual(ping["pong"] as? Bool, true)

        try client.send(#"{"id":10,"op":"shutdown","auth":"socket-test-token"}"# + "\n")
        _ = try client.readObject()
        XCTAssertEqual(waitForExit(handle), 0)
    }

    func testSocketServerAcceptsFinalLineWithoutNewlineAtEOF() throws {
        let dir = makeSocketTempDir("eof")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let (server, diagnostics) = makeServer(socketPath: socketPath)
        let handle = launchServer(server, diagnostics: diagnostics)
        let client = try connectWhenReady(path: socketPath, handle: handle)

        try client.send(#"{"id":7,"op":"ping","auth":"socket-test-token"}"#)
        client.shutdownWrite()
        let reply = try client.readObject()
        XCTAssertEqual(reply["id"] as? Int, 7)
        XCTAssertEqual(reply["ok"] as? Bool, true)
        XCTAssertTrue(try client.readLine() == nil)

        let second = try SocketTestClient(path: socketPath)
        try second.send(#"{"id":8,"op":"shutdown","auth":"socket-test-token"}"# + "\n")
        let shutdown = try second.readObject()
        XCTAssertEqual(shutdown["shutdown"] as? Bool, true)
        XCTAssertEqual(waitForExit(handle), 0)
    }

    func testSocketServerSecondInstanceRefusedAndFirstStillServes() throws {
        let dir = makeSocketTempDir("lock")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let (server1, diagnostics1) = makeServer(socketPath: socketPath)
        let handle1 = launchServer(server1, diagnostics: diagnostics1)
        let client = try connectWhenReady(path: socketPath, handle: handle1)

        let (server2, diagnostics2) = makeServer(socketPath: socketPath)
        XCTAssertEqual(server2.run(), 1)
        XCTAssertTrue(diagnostics2.joined.contains("already running"), diagnostics2.joined)
        XCTAssertEqual(modeOf(socketPath), 0o600)
        XCTAssertEqual(kindOf(socketPath), S_IFSOCK)

        try client.send(#"{"id":1,"op":"ping","auth":"socket-test-token"}"# + "\n")
        let ping = try client.readObject()
        XCTAssertEqual(ping["ok"] as? Bool, true)

        try client.send(#"{"id":2,"op":"shutdown","auth":"socket-test-token"}"# + "\n")
        _ = try client.readObject()
        XCTAssertEqual(waitForExit(handle1), 0)
        XCTAssertFalse(FileManager.default.fileExists(atPath: socketPath))

        // The lock file is reusable after the first server exits.
        let (server3, diagnostics3) = makeServer(socketPath: socketPath)
        let handle3 = launchServer(server3, diagnostics: diagnostics3)
        let client3 = try connectWhenReady(path: socketPath, handle: handle3)
        try client3.send(#"{"id":3,"op":"shutdown","auth":"socket-test-token"}"# + "\n")
        _ = try client3.readObject()
        XCTAssertEqual(waitForExit(handle3), 0)
    }

    func testSocketServerRemovesStaleSocketOnlyUnderStrictValidation() throws {
        let dir = makeSocketTempDir("stale")
        defer { removeTempDir(dir) }

        // A stale owner-only socket is removed and replaced.
        let stalePath = dir + "/stale.sock"
        let staleFD = try makeUnixSocket(at: stalePath, mode: 0o600)
        _ = Darwin.close(staleFD)
        XCTAssertEqual(kindOf(stalePath), S_IFSOCK)
        let (server, diagnostics) = makeServer(socketPath: stalePath)
        let handle = launchServer(server, diagnostics: diagnostics)
        let client = try connectWhenReady(path: stalePath, handle: handle)
        XCTAssertTrue(diagnostics.joined.contains("removed stale socket"))
        try client.send(#"{"id":1,"op":"shutdown","auth":"socket-test-token"}"# + "\n")
        _ = try client.readObject()
        XCTAssertEqual(waitForExit(handle), 0)
        XCTAssertFalse(FileManager.default.fileExists(atPath: stalePath))

        // A regular file at the socket path is never removed.
        let filePath = dir + "/file.sock"
        XCTAssertTrue(FileManager.default.createFile(atPath: filePath, contents: Data("keep".utf8)))
        let (fileServer, fileDiagnostics) = makeServer(socketPath: filePath)
        XCTAssertEqual(fileServer.run(), 1)
        XCTAssertTrue(fileDiagnostics.joined.contains("not a Unix socket"))
        XCTAssertEqual(try String(contentsOfFile: filePath), "keep")

        // A symlink at the socket path is never followed or removed.
        let linkPath = dir + "/link.sock"
        XCTAssertEqual(symlink(filePath, linkPath), 0)
        let (linkServer, linkDiagnostics) = makeServer(socketPath: linkPath)
        XCTAssertEqual(linkServer.run(), 1)
        XCTAssertTrue(linkDiagnostics.joined.contains("symlink"))
        XCTAssertEqual(kindOf(linkPath), S_IFLNK)
        XCTAssertEqual(try String(contentsOfFile: filePath), "keep")

        // A stale socket with loose permissions is refused and preserved.
        let loosePath = dir + "/loose.sock"
        let looseFD = try makeUnixSocket(at: loosePath, mode: 0o666)
        _ = Darwin.close(looseFD)
        let (looseServer, looseDiagnostics) = makeServer(socketPath: loosePath)
        XCTAssertEqual(looseServer.run(), 1)
        XCTAssertTrue(looseDiagnostics.joined.contains("owner-only"))
        XCTAssertEqual(kindOf(loosePath), S_IFSOCK)
        XCTAssertEqual(modeOf(loosePath), 0o666)

        // A symlinked parent directory is rejected.
        let realParent = dir + "/real-parent"
        try FileManager.default.createDirectory(atPath: realParent, withIntermediateDirectories: false)
        _ = chmod(realParent, 0o700)
        let linkedParent = dir + "/linked-parent"
        XCTAssertEqual(symlink(realParent, linkedParent), 0)
        let (parentServer, parentDiagnostics) = makeServer(
            socketPath: linkedParent + "/native.sock"
        )
        XCTAssertEqual(parentServer.run(), 1)
        XCTAssertTrue(parentDiagnostics.joined.contains("parent directory rejected"))
        XCTAssertFalse(FileManager.default.fileExists(atPath: realParent + "/native.sock"))
    }

    func testSocketServerRefusesLiveUnlockedSocket() throws {
        let dir = makeSocketTempDir("live")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let listenerFD = try makeUnixSocket(at: socketPath, mode: 0o600, listen: true)
        defer {
            _ = Darwin.close(listenerFD)
            _ = unlink(socketPath)
        }
        let (server, diagnostics) = makeServer(socketPath: socketPath)
        XCTAssertEqual(server.run(), 1)
        XCTAssertTrue(diagnostics.joined.contains("already in use"), diagnostics.joined)
        XCTAssertEqual(kindOf(socketPath), S_IFSOCK)
    }

    func testSocketServerConcurrentClientsAndConnectionLimit() throws {
        let dir = makeSocketTempDir("clients")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let (server, diagnostics) = makeServer(socketPath: socketPath, maxClients: 2)
        let handle = launchServer(server, diagnostics: diagnostics)
        let first = try connectWhenReady(path: socketPath, handle: handle)
        let second = try SocketTestClient(path: socketPath)

        try first.send(#"{"id":1,"op":"ping","auth":"socket-test-token"}"# + "\n")
        try second.send(#"{"id":2,"op":"ping","auth":"socket-test-token"}"# + "\n")
        let replyOne = try first.readObject()
        let replyTwo = try second.readObject()
        XCTAssertEqual(replyOne["id"] as? Int, 1)
        XCTAssertEqual(replyOne["ok"] as? Bool, true)
        XCTAssertEqual(replyTwo["id"] as? Int, 2)
        XCTAssertEqual(replyTwo["ok"] as? Bool, true)

        // Second sequential request on the same persistent connection.
        try first.send(#"{"id":3,"op":"health","auth":"socket-test-token"}"# + "\n")
        let health = try first.readObject()
        XCTAssertEqual(health["id"] as? Int, 3)
        XCTAssertEqual(health["ok"] as? Bool, true)

        // A third concurrent client is rejected once the bound is reached.
        let third = try SocketTestClient(path: socketPath)
        let sendFailed = (try? third.send(#"{"id":4,"op":"ping","auth":"socket-test-token"}"# + "\n")) == nil
        if !sendFailed {
            XCTAssertNil(try third.readLine())
        }
        let deadline = Date().addingTimeInterval(2.0)
        while !diagnostics.joined.contains("connection limit 2 reached"), Date() < deadline {
            usleep(10_000)
        }
        XCTAssertTrue(diagnostics.joined.contains("connection limit 2 reached"))

        try first.send(#"{"id":5,"op":"shutdown","auth":"socket-test-token"}"# + "\n")
        let shutdown = try first.readObject()
        XCTAssertEqual(shutdown["shutdown"] as? Bool, true)
        XCTAssertEqual(waitForExit(handle), 0)
    }

    func testSocketServerSameUidPeerPolicy() {
        XCTAssertTrue(HelperSocketSecurity.peerAllowed(uid: 501, expectedUID: 501))
        XCTAssertFalse(HelperSocketSecurity.peerAllowed(uid: 501, expectedUID: 502))
        XCTAssertFalse(HelperSocketSecurity.peerAllowed(uid: 0, expectedUID: 501))
    }

    func testSocketServerSurvivesClientDisconnectMidLine() throws {
        let dir = makeSocketTempDir("partial")
        defer { removeTempDir(dir) }
        let socketPath = dir + "/native.sock"
        let (server, diagnostics) = makeServer(socketPath: socketPath)
        let handle = launchServer(server, diagnostics: diagnostics)

        let partial = try connectWhenReady(path: socketPath, handle: handle)
        try partial.send(#"{"id":1,"op":"pi"#)
        partial.close()
        usleep(50_000)

        let client = try SocketTestClient(path: socketPath)
        try client.send(#"{"id":2,"op":"ping","auth":"socket-test-token"}"# + "\n")
        let reply = try client.readObject()
        XCTAssertEqual(reply["id"] as? Int, 2)
        XCTAssertEqual(reply["ok"] as? Bool, true)
        XCTAssertEqual(reply["pong"] as? Bool, true)

        try client.send(#"{"id":3,"op":"shutdown","auth":"socket-test-token"}"# + "\n")
        _ = try client.readObject()
        XCTAssertEqual(waitForExit(handle), 0)
    }
}
