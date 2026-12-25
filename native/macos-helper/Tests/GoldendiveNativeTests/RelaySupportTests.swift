import Darwin
import Foundation
import XCTest
@testable import GoldendiveNativeCore

final class RelaySupportTests: XCTestCase {
    private func makeDir(_ path: String) throws {
        try FileManager.default.createDirectory(
            atPath: path,
            withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )
    }

    private func mode(_ path: String) -> mode_t {
        var st = stat()
        precondition(lstat(path, &st) == 0, "lstat failed for \(path)")
        return st.st_mode & 0o777
    }

    private func isDirectory(_ path: String) -> Bool {
        var st = stat()
        precondition(lstat(path, &st) == 0, "lstat failed for \(path)")
        return (st.st_mode & S_IFMT) == S_IFDIR
    }

    func testRelayPathsCreatePrivateLogDirAndAuditFile() throws {
        let root = "/tmp/gdrelaypaths-\(UUID().uuidString.prefix(8))"
        let home = root + "/home"
        let tmp = root + "/tmp"
        try makeDir(home)
        try makeDir(tmp)
        defer { try? FileManager.default.removeItem(atPath: root) }

        let paths = try RelayPathPrep.prepare(
            homeDirectory: home,
            temporaryDirectory: tmp,
            uid: geteuid()
        )
        XCTAssertEqual(paths.logDirectory, home + "/Library/Logs/Goldendive")
        XCTAssertEqual(paths.auditFile, paths.logDirectory + "/relay-audit.jsonl")
        XCTAssertEqual(paths.controlSocket, tmp + "/goldendive-input-relay-\(geteuid()).sock")
        XCTAssertEqual(mode(paths.logDirectory), 0o700)
        XCTAssertTrue(isDirectory(paths.logDirectory))
        XCTAssertEqual(mode(paths.auditFile), 0o600)
        XCTAssertFalse(isDirectory(paths.auditFile))

        // Re-running fixes loose audit permissions and keeps per-user paths.
        XCTAssertEqual(chmod(paths.auditFile, 0o644), 0)
        let again = try RelayPathPrep.prepare(
            homeDirectory: home,
            temporaryDirectory: tmp,
            uid: geteuid()
        )
        XCTAssertEqual(again, paths)
        XCTAssertEqual(mode(again.auditFile), 0o600)
    }

    func testRelayPathsRejectSymlinkAuditAndFallbackLongTmp() throws {
        let root = "/tmp/gdrelaypaths-\(UUID().uuidString.prefix(8))"
        let home = root + "/home"
        let tmp = root + "/tmp"
        try makeDir(home)
        try makeDir(tmp)
        defer { try? FileManager.default.removeItem(atPath: root) }

        let paths = try RelayPathPrep.prepare(
            homeDirectory: home,
            temporaryDirectory: tmp,
            uid: geteuid()
        )
        unlink(paths.auditFile)
        let target = root + "/target"
        XCTAssertEqual(open(target, O_WRONLY | O_CREAT, 0o600) >= 0, true)
        XCTAssertEqual(symlink(target, paths.auditFile), 0)
        XCTAssertThrowsError(try RelayPathPrep.prepare(
            homeDirectory: home,
            temporaryDirectory: tmp,
            uid: geteuid()
        ))

        // A TMPDIR path that makes the socket too long falls back to
        // Application Support with a private 0700 directory.
        unlink(paths.auditFile)
        let longTmp = root + "/" + String(repeating: "a", count: 90)
        let fallback = try RelayPathPrep.prepare(
            homeDirectory: home,
            temporaryDirectory: longTmp,
            uid: geteuid()
        )
        let supportDir = home + "/Library/Application Support/Goldendive"
        XCTAssertEqual(fallback.controlSocket, supportDir + "/relay-\(geteuid()).sock")
        XCTAssertEqual(mode(supportDir), 0o700)
        XCTAssertLessThanOrEqual(fallback.controlSocket.utf8.count, RelayPathPrep.maxUnixSocketPathBytes)
    }

    func testRelayControlClientRoundTripAndValidation() throws {
        let dir = "/tmp/gdrelaysock-\(UUID().uuidString.prefix(8))"
        try makeDir(dir)
        defer { try? FileManager.default.removeItem(atPath: dir) }
        let path = dir + "/ctl.sock"
        let serverFD = socket(AF_UNIX, SOCK_STREAM, 0)
        XCTAssertGreaterThanOrEqual(serverFD, 0)
        var addr = sockaddr_un()
        addr.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        addr.sun_family = sa_family_t(AF_UNIX)
        let pathBytes = Array(path.utf8CString)
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            pathBytes.withUnsafeBytes { src in
                raw.baseAddress?.copyMemory(from: src.baseAddress!, byteCount: pathBytes.count)
            }
        }
        let bindRC = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                Darwin.bind(serverFD, sa, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        XCTAssertEqual(bindRC, 0)
        XCTAssertEqual(listen(serverFD, 1), 0)
        let accepted = DispatchSemaphore(value: 0)
        DispatchQueue.global(qos: .userInitiated).async {
            let cfd = accept(serverFD, nil, nil)
            if cfd >= 0 {
                var buf = [UInt8](repeating: 0, count: 512)
                let n = recv(cfd, &buf, buf.count, 0)
                let request = String(bytes: buf[0..<max(n, 0)], encoding: .utf8) ?? ""
                let echo = request.contains("\"cmd\":\"high-risk on\"") ? "true" : "false"
                let reply = "{\"ok\":true,\"cmd\":\"high-risk on\",\"echo\":\(echo)}\n"
                _ = reply.withCString { send(cfd, $0, strlen($0), 0) }
                close(cfd)
            }
            close(serverFD)
            accepted.signal()
        }
        let reply = try RelayControlClient.request(
            socketPath: path,
            command: "high-risk on",
            timeout: 2.0
        )
        XCTAssertEqual(reply.raw["ok"] as? Bool, true)
        XCTAssertEqual(reply.raw["echo"] as? Bool, true)
        XCTAssertEqual(accepted.wait(timeout: .now() + 2), .success)

        XCTAssertThrowsError(try RelayControlClient.request(
            socketPath: path,
            command: "bad\"cmd",
            timeout: 0.1
        ))
        XCTAssertThrowsError(try RelayControlClient.request(
            socketPath: "/" + String(repeating: "x", count: 120),
            command: "status",
            timeout: 0.1
        ))
    }
}
