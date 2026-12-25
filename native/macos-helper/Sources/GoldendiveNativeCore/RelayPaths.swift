import Darwin
import Foundation

public struct RelayPaths: Equatable, Sendable {
    public let logDirectory: String
    public let auditFile: String
    public let controlSocket: String

    public init(logDirectory: String, auditFile: String, controlSocket: String) {
        self.logDirectory = logDirectory
        self.auditFile = auditFile
        self.controlSocket = controlSocket
    }
}

public enum RelayPathError: Error, LocalizedError, Equatable {
    case directoryRejected(String)
    case auditFileRejected(String)
    case socketPathTooLong
    case system(String, Int32)

    public var errorDescription: String? {
        switch self {
        case .directoryRejected(let path):
            return "relay log directory is not a private owner-only directory: \(path)"
        case .auditFileRejected(let path):
            return "relay audit file is not a private owner-only regular file: \(path)"
        case .socketPathTooLong:
            return "relay control socket path is too long for a Unix socket"
        case .system(let op, let code):
            return "\(op) failed: \(String(cString: strerror(code))) (\(code))"
        }
    }
}

/// Prepares per-user relay paths without creating fixed `/tmp` paths:
/// - log dir: `~/Library/Logs/Goldendive` (0700)
/// - audit: `<log dir>/relay-audit.jsonl` (0600, appended by worker)
/// - socket: `$TMPDIR/goldendive-input-relay-<uid>.sock`, falling back to
///   `~/Library/Application Support/Goldendive/relay-<uid>.sock` (0700 dir).
public enum RelayPathPrep {
    public static let maxUnixSocketPathBytes = 103

    public static func defaultTemporaryDirectory() -> String {
        if let tmp = ProcessInfo.processInfo.environment["TMPDIR"],
           tmp.hasPrefix("/") {
            return tmp
        }
        return NSTemporaryDirectory()
    }

    public static func prepare(
        homeDirectory: String = FileManager.default.homeDirectoryForCurrentUser.path,
        temporaryDirectory: String = RelayPathPrep.defaultTemporaryDirectory(),
        uid: uid_t = geteuid()
    ) throws -> RelayPaths {
        let homeURL = URL(fileURLWithPath: homeDirectory, isDirectory: true)
        let logDir = homeURL
            .appendingPathComponent("Library", isDirectory: true)
            .appendingPathComponent("Logs", isDirectory: true)
            .appendingPathComponent("Goldendive", isDirectory: true)
            .path
        try ensureDirectory(logDir, uid: uid)

        let audit = (logDir as NSString).appendingPathComponent("relay-audit.jsonl")
        try ensureAuditFile(audit, uid: uid)

        let tmpURL = URL(fileURLWithPath: temporaryDirectory, isDirectory: true)
        let tmpSocket = tmpURL
            .appendingPathComponent("goldendive-input-relay-\(uid).sock").path
        var socketPath = tmpSocket
        if socketPath.utf8.count > maxUnixSocketPathBytes {
            let supportDir = homeURL
                .appendingPathComponent("Library", isDirectory: true)
                .appendingPathComponent("Application Support", isDirectory: true)
                .appendingPathComponent("Goldendive", isDirectory: true)
                .path
            try ensureDirectory(supportDir, uid: uid)
            socketPath = (supportDir as NSString)
                .appendingPathComponent("relay-\(uid).sock")
            if socketPath.utf8.count > maxUnixSocketPathBytes {
                throw RelayPathError.socketPathTooLong
            }
        }
        return RelayPaths(
            logDirectory: logDir,
            auditFile: audit,
            controlSocket: socketPath
        )
    }

    private static func ensureDirectory(_ path: String, uid: uid_t) throws {
        var st = stat()
        if lstat(path, &st) != 0 {
            if errno != ENOENT {
                throw RelayPathError.system("lstat(\(path))", errno)
            }
            do {
                try FileManager.default.createDirectory(
                    atPath: path,
                    withIntermediateDirectories: true,
                    attributes: [.posixPermissions: 0o700]
                )
            } catch {
                throw RelayPathError.directoryRejected(path)
            }
        }
        guard lstat(path, &st) == 0 else {
            throw RelayPathError.directoryRejected(path)
        }
        guard (st.st_mode & S_IFMT) == S_IFDIR, st.st_uid == uid else {
            throw RelayPathError.directoryRejected(path)
        }
        if (st.st_mode & 0o777) != 0o700 {
            guard chmod(path, 0o700) == 0 else {
                throw RelayPathError.system("chmod(\(path))", errno)
            }
            guard lstat(path, &st) == 0, (st.st_mode & 0o777) == 0o700 else {
                throw RelayPathError.directoryRejected(path)
            }
        }
    }

    private static func ensureAuditFile(_ path: String, uid: uid_t) throws {
        let fd = open(
            path,
            O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC | O_NOFOLLOW,
            mode_t(0o600)
        )
        guard fd >= 0 else {
            throw RelayPathError.system("open(\(path))", errno)
        }
        defer { close(fd) }
        var st = stat()
        guard fstat(fd, &st) == 0 else {
            throw RelayPathError.system("fstat(\(path))", errno)
        }
        guard (st.st_mode & S_IFMT) == S_IFREG, st.st_nlink == 1,
              st.st_uid == uid else {
            throw RelayPathError.auditFileRejected(path)
        }
        if (st.st_mode & 0o777) != 0o600 {
            guard fchmod(fd, 0o600) == 0, fstat(fd, &st) == 0,
                  (st.st_mode & 0o777) == 0o600 else {
                throw RelayPathError.auditFileRejected(path)
            }
        }
    }
}
