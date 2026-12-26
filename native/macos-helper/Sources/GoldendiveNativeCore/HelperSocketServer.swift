import Darwin
import Foundation

// MARK: - Launch mode

public enum HelperLaunchMode: Equatable, Sendable {
    case stdio
    case socket(path: String)
}

public enum HelperLaunchError: Error, LocalizedError, Equatable, Sendable {
    case missingSocketPathValue(flag: String)
    case conflictingSocketFlags
    case homeUnavailable

    public var errorDescription: String? {
        switch self {
        case .missingSocketPathValue(let flag):
            return "missing path value for \(flag)"
        case .conflictingSocketFlags:
            return "only one --socket/--serve-socket option may be given"
        case .homeUnavailable:
            return "--socket without an explicit path requires HOME to be set"
        }
    }
}

/// Parses helper launch flags shared by `GoldendiveNative` and `Goldendive --helper`.
///
/// With no socket flag the helper keeps its default stdin/stdout JSONL mode.
/// `--socket [PATH]` takes an optional path (default `~/.local/state/goldendive/native.sock`);
/// `--serve-socket PATH` requires an explicit path. `--socket=PATH` and
/// `--serve-socket=PATH` are also accepted.
public enum HelperLaunch {
    public static let socketFlag = "--socket"
    public static let socketPrefix = "--socket="
    public static let serveSocketFlag = "--serve-socket"
    public static let serveSocketPrefix = "--serve-socket="
    public static let defaultSocketRelativePath = ".local/state/goldendive/native.sock"

    public static func defaultSocketPath(home: String) -> String {
        (home as NSString).appendingPathComponent(defaultSocketRelativePath)
    }

    public static func parse(
        arguments: [String],
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) throws -> HelperLaunchMode {
        var socketRequested = false
        var explicitPath: String?
        var index = 0

        func record(_ value: String?) throws {
            guard !socketRequested else { throw HelperLaunchError.conflictingSocketFlags }
            socketRequested = true
            explicitPath = value
        }

        while index < arguments.count {
            let argument = arguments[index]
            if argument == socketFlag {
                if index + 1 < arguments.count, !arguments[index + 1].hasPrefix("-") {
                    try record(arguments[index + 1])
                    index += 1
                } else {
                    try record(nil)
                }
            } else if argument.hasPrefix(socketPrefix) {
                let value = String(argument.dropFirst(socketPrefix.count))
                guard !value.isEmpty else {
                    throw HelperLaunchError.missingSocketPathValue(flag: socketPrefix)
                }
                try record(value)
            } else if argument == serveSocketFlag {
                guard index + 1 < arguments.count,
                      !arguments[index + 1].isEmpty,
                      !arguments[index + 1].hasPrefix("-") else {
                    throw HelperLaunchError.missingSocketPathValue(flag: serveSocketFlag)
                }
                try record(arguments[index + 1])
                index += 1
            } else if argument.hasPrefix(serveSocketPrefix) {
                let value = String(argument.dropFirst(serveSocketPrefix.count))
                guard !value.isEmpty else {
                    throw HelperLaunchError.missingSocketPathValue(flag: serveSocketPrefix)
                }
                try record(value)
            }
            index += 1
        }

        guard socketRequested else { return .stdio }
        if let explicitPath { return .socket(path: explicitPath) }
        guard let home = environment["HOME"], home.hasPrefix("/") else {
            throw HelperLaunchError.homeUnavailable
        }
        return .socket(path: defaultSocketPath(home: home))
    }
}

// MARK: - Path validation and preparation

public enum HelperSocketError: Error, LocalizedError, Equatable, Sendable {
    case invalidSocketPath(String)
    case socketPathTooLong
    case parentDirectoryRejected(String)
    case existingSocketRejected(String)
    case anotherInstanceRunning
    case socketInUse
    case system(String, Int32)

    public var errorDescription: String? {
        switch self {
        case .invalidSocketPath(let reason):
            return "invalid socket path: \(reason)"
        case .socketPathTooLong:
            return "socket path is too long for AF_UNIX (max \(HelperSocketPathPrep.maxUnixSocketPathBytes) bytes)"
        case .parentDirectoryRejected(let path):
            return "parent directory rejected (must be a real directory owned by the current user): \(path)"
        case .existingSocketRejected(let reason):
            return "existing socket path rejected: \(reason)"
        case .anotherInstanceRunning:
            return "another helper instance is already running for this socket"
        case .socketInUse:
            return "helper socket is already in use"
        case .system(let operation, let code):
            return "\(operation) failed: \(String(cString: strerror(code))) (\(code))"
        }
    }
}

public struct PreparedSocketPath: Equatable, Sendable {
    public let socketPath: String
    public let parentPath: String

    public init(socketPath: String, parentPath: String) {
        self.socketPath = socketPath
        self.parentPath = parentPath
    }
}

/// Validates and prepares the helper socket path and its private parent directory.
///
/// The socket path must be absolute, contain no `.`/`..`/empty components, and fit
/// in `sockaddr_un.sun_path` (103 UTF-8 bytes plus NUL). The parent directory is
/// created with mode 0700 when missing; an existing parent must be a real directory
/// owned by the current user (symlinks and foreign-owned directories are refused)
/// and is tightened to 0700. An existing socket entry must be a non-symlink Unix
/// socket owned by the current user with owner-only permissions; stale-socket
/// removal happens later while holding the single-instance lock.
public enum HelperSocketPathPrep {
    public static let maxUnixSocketPathBytes = 103

    public static func validate(_ socketPath: String) throws {
        guard socketPath.hasPrefix("/") else {
            throw HelperSocketError.invalidSocketPath("must be absolute")
        }
        guard !socketPath.unicodeScalars.contains(where: { $0.value == 0 }) else {
            throw HelperSocketError.invalidSocketPath("must not contain NUL")
        }
        guard socketPath.utf8.count <= maxUnixSocketPathBytes else {
            throw HelperSocketError.socketPathTooLong
        }
        let components = socketPath
            .split(separator: "/", omittingEmptySubsequences: false)
            .dropFirst()
        guard !components.isEmpty else {
            throw HelperSocketError.invalidSocketPath("must name a socket file")
        }
        for component in components {
            if component.isEmpty {
                throw HelperSocketError.invalidSocketPath("must not contain empty components or a trailing slash")
            }
            if component == "." || component == ".." {
                throw HelperSocketError.invalidSocketPath("must not contain '.' or '..' components")
            }
        }
    }

    public static func prepare(
        socketPath: String,
        uid: uid_t = geteuid()
    ) throws -> PreparedSocketPath {
        try validate(socketPath)
        let rawParent = (socketPath as NSString).deletingLastPathComponent
        let parentPath = rawParent.isEmpty ? "/" : rawParent
        try ensurePrivateDirectory(parentPath, uid: uid)
        try validateExistingSocketIfPresent(socketPath, uid: uid)
        return PreparedSocketPath(socketPath: socketPath, parentPath: parentPath)
    }

    public static func ensurePrivateDirectory(
        _ path: String,
        uid: uid_t = geteuid()
    ) throws {
        var info = stat()
        if lstat(path, &info) != 0 {
            guard errno == ENOENT else {
                throw HelperSocketError.system("lstat(\(path))", errno)
            }
            do {
                try FileManager.default.createDirectory(
                    atPath: path,
                    withIntermediateDirectories: true,
                    attributes: [.posixPermissions: 0o700]
                )
            } catch {
                throw HelperSocketError.parentDirectoryRejected(path)
            }
        }
        guard lstat(path, &info) == 0 else {
            throw HelperSocketError.parentDirectoryRejected(path)
        }
        guard (info.st_mode & S_IFMT) == S_IFDIR, info.st_uid == uid else {
            throw HelperSocketError.parentDirectoryRejected(path)
        }
        if (info.st_mode & 0o777) != 0o700 {
            guard chmod(path, 0o700) == 0 else {
                throw HelperSocketError.system("chmod(\(path))", errno)
            }
            guard lstat(path, &info) == 0, (info.st_mode & 0o777) == 0o700 else {
                throw HelperSocketError.parentDirectoryRejected(path)
            }
        }
    }

    static func validateExistingSocketIfPresent(_ path: String, uid: uid_t) throws {
        var info = stat()
        if lstat(path, &info) != 0 {
            if errno == ENOENT { return }
            throw HelperSocketError.system("lstat(\(path))", errno)
        }
        try validateExistingSocketStat(&info, path: path, uid: uid)
    }

    static func validateExistingSocketStat(_ info: inout stat, path: String, uid: uid_t) throws {
        let kind = info.st_mode & S_IFMT
        if kind == S_IFLNK {
            throw HelperSocketError.existingSocketRejected("\(path) is a symlink")
        }
        guard kind == S_IFSOCK else {
            throw HelperSocketError.existingSocketRejected("\(path) exists and is not a Unix socket")
        }
        guard info.st_uid == uid else {
            throw HelperSocketError.existingSocketRejected("\(path) is owned by another user")
        }
        guard (info.st_mode & 0o077) == 0 else {
            let mode = String(info.st_mode & 0o777, radix: 8)
            throw HelperSocketError.existingSocketRejected(
                "\(path) permissions \(mode) are not owner-only"
            )
        }
    }
}

public enum HelperSocketSecurity {
    /// Same-UID peer policy used with `getpeereid(2)` on accepted connections.
    public static func peerAllowed(uid: uid_t, expectedUID: uid_t) -> Bool {
        uid == expectedUID
    }
}

// MARK: - Unix socket server

private nonisolated(unsafe) var helperSocketSignalWriteFD: Int32 = -1

private struct SocketInodeIdentity: Equatable {
    let device: dev_t
    let inode: ino_t
    let uid: uid_t
}

private struct PendingWriteBuffer {
    private var bytes: [UInt8] = []
    private var offset = 0

    var isEmpty: Bool { offset >= bytes.count }
    var count: Int { max(0, bytes.count - offset) }

    mutating func append(_ data: Data) {
        if offset == bytes.count {
            bytes.removeAll(keepingCapacity: true)
            offset = 0
        }
        bytes.append(contentsOf: data)
    }

    mutating func consume(_ count: Int) {
        offset += count
        if offset >= bytes.count {
            bytes.removeAll(keepingCapacity: true)
            offset = 0
        } else if offset >= 1 << 20 {
            bytes.removeFirst(offset)
            offset = 0
        }
    }

    mutating func withUnsafeChunk<Result>(
        _ body: (UnsafeRawPointer, Int) throws -> Result
    ) rethrows -> Result {
        try bytes.withUnsafeBytes { raw in
            try body(raw.baseAddress!.advanced(by: offset), bytes.count - offset)
        }
    }
}

private struct ClientState {
    let fd: Int32
    var framer: LineFramer
    var pending: PendingWriteBuffer
    var readClosed: Bool
    var closeAfterWrite: Bool
    var pendingOverflow: Bool
}

private enum StopReason: Equatable {
    case shutdown
    case signal
}

/// Owner-only JSONL helper server over AF_UNIX.
///
/// - Path: explicit `--socket`/`--serve-socket` or `~/.local/state/goldendive/native.sock`.
/// - Parent directory: 0700, owned by current user, no symlink.
/// - Socket: real socket (never a symlink/regular file), mode 0600, owner current UID.
/// - Single instance: `flock(LOCK_EX|LOCK_NB)` on `<socket>.lock` (0600, kept on disk).
/// - Stale sockets: only removed after the lock is held, the path is an owner-only
///   socket inode owned by the current UID, and a connect probe is refused.
/// - Peers: `getpeereid(2)` must report the current effective UID.
/// - Auth: socket mode requires `GOLDENDIVE_HELPER_TOKEN`; a missing token is
///   rejected before binding so the socket can never be unauthenticated.
/// - Protocol: one JSON request per line, one JSON reply line; reuses `HelperSession`
///   (per-request auth token check, 1 MiB request line cap, oversized recovery).
/// - Concurrency: single-threaded poll loop; multiple clients (bounded, default 16)
///   and multiple sequential requests per connection share one `HelperSession`.
/// - Shutdown: authenticated `shutdown`/`bye` replies, flushes pending writes, and
///   closes the listener; SIGINT/SIGTERM stop the loop. Cleanup removes only the
///   socket inode this server bound; diagnostics go to the supplied stderr sink.
public final class HelperSocketServer: @unchecked Sendable {
    public static let defaultMaxClients = 16
    public static let maxPendingWriteBytes = 64 * 1024 * 1024

    private var session: HelperSession
    private let socketPath: String
    private let maxClients: Int
    private let handleSignals: Bool
    private let diagnostics: @Sendable (String) -> Void

    private var listenerFD: Int32 = -1
    private var lockFD: Int32 = -1
    private var signalReadFD: Int32 = -1
    private var signalWriteFD: Int32 = -1
    private var oldSIGINT: sig_t?
    private var oldSIGTERM: sig_t?
    private var signalsInstalled = false
    private var boundIdentity: SocketInodeIdentity?
    private var clients: [Int32: ClientState] = [:]
    private var hasRun = false

    public init(
        socketPath: String,
        session: HelperSession,
        maxClients: Int = HelperSocketServer.defaultMaxClients,
        handleSignals: Bool = true,
        diagnostics: @escaping @Sendable (String) -> Void = { _ in }
    ) {
        self.socketPath = socketPath
        self.session = session
        self.maxClients = max(1, maxClients)
        self.handleSignals = handleSignals
        self.diagnostics = diagnostics
    }

    /// Runs until authenticated shutdown/bye, SIGINT/SIGTERM, or a setup/poll error.
    /// Returns 0 for a clean stop and 1 for setup/runtime failures.
    public func run() -> Int32 {
        guard !hasRun else { return 1 }
        guard session.auth.isRequired else {
            diagnostics(HelperAuth.socketTokenRequiredMessage)
            return 1
        }
        hasRun = true
        defer { cleanup() }
        do {
            try setup()
        } catch {
            diagnostics("socket error: \(Self.describe(error))")
            return 1
        }
        return eventLoop()
    }

    // MARK: setup / cleanup

    private func setup() throws {
        let uid = geteuid()
        let prepared = try HelperSocketPathPrep.prepare(socketPath: socketPath, uid: uid)
        lockFD = try acquireLock(path: prepared.socketPath, uid: uid)
        try removeStaleSocketIfNeeded(path: prepared.socketPath, uid: uid)

        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw HelperSocketError.system("socket", errno) }
        listenerFD = fd
        _ = fcntl(fd, F_SETFD, FD_CLOEXEC)
        setNoSigPipe(fd)

        let address = try unixAddress(for: prepared.socketPath)
        let previousMask = umask(0o077)
        let bindResult = withUnsafePointer(to: address) { pointer -> Int32 in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockaddrPointer in
                Darwin.bind(
                    fd,
                    sockaddrPointer,
                    socklen_t(MemoryLayout<sockaddr_un>.size)
                )
            }
        }
        umask(previousMask)
        if bindResult != 0 {
            let code = errno
            if code == EADDRINUSE { throw HelperSocketError.socketInUse }
            throw HelperSocketError.system("bind(\(prepared.socketPath))", code)
        }

        var info = stat()
        guard lstat(prepared.socketPath, &info) == 0 else {
            throw HelperSocketError.system("lstat(\(prepared.socketPath))", errno)
        }
        guard (info.st_mode & S_IFMT) == S_IFSOCK, info.st_uid == uid else {
            throw HelperSocketError.existingSocketRejected(
                "bound socket at \(prepared.socketPath) failed ownership/type validation"
            )
        }
        boundIdentity = SocketInodeIdentity(device: info.st_dev, inode: info.st_ino, uid: info.st_uid)

        guard chmod(prepared.socketPath, 0o600) == 0 else {
            throw HelperSocketError.system("chmod(\(prepared.socketPath))", errno)
        }
        guard let recorded = boundIdentity,
              lstat(prepared.socketPath, &info) == 0,
              (info.st_mode & S_IFMT) == S_IFSOCK,
              (info.st_mode & 0o777) == 0o600,
              info.st_uid == uid,
              info.st_dev == recorded.device,
              info.st_ino == recorded.inode else {
            throw HelperSocketError.existingSocketRejected(
                "socket at \(prepared.socketPath) could not be verified as owner-only 0600"
            )
        }
        guard listen(fd, Int32(max(16, maxClients))) == 0 else {
            throw HelperSocketError.system("listen(\(prepared.socketPath))", errno)
        }
        let flags = fcntl(fd, F_GETFL, 0)
        if flags >= 0 {
            _ = fcntl(fd, F_SETFL, flags | O_NONBLOCK)
        }
        if handleSignals {
            try installSignalHandlers()
        }
        diagnostics(
            "socket listening path=\(prepared.socketPath) max_clients=\(maxClients)"
        )
    }

    private func cleanup() {
        for fd in Array(clients.keys) {
            closeClient(fd)
        }
        clients.removeAll()
        if signalsInstalled {
            if let oldSIGINT {
                _ = Darwin.signal(SIGINT, oldSIGINT)
            } else {
                _ = Darwin.signal(SIGINT, SIG_DFL)
            }
            if let oldSIGTERM {
                _ = Darwin.signal(SIGTERM, oldSIGTERM)
            } else {
                _ = Darwin.signal(SIGTERM, SIG_DFL)
            }
            signalsInstalled = false
        }
        helperSocketSignalWriteFD = -1
        if signalReadFD >= 0 {
            _ = close(signalReadFD)
            signalReadFD = -1
        }
        if signalWriteFD >= 0 {
            _ = close(signalWriteFD)
            signalWriteFD = -1
        }
        if listenerFD >= 0 {
            _ = close(listenerFD)
            listenerFD = -1
        }
        if let identity = boundIdentity {
            removeBoundSocketIfUnchanged(identity: identity)
            boundIdentity = nil
        }
        if lockFD >= 0 {
            // The lock file itself is intentionally left in place; flock is released
            // when the descriptor closes and a stale file is safe to reuse.
            _ = close(lockFD)
            lockFD = -1
        }
    }

    private func installSignalHandlers() throws {
        var pipeFDs: [Int32] = [-1, -1]
        guard pipe(&pipeFDs) == 0 else {
            throw HelperSocketError.system("pipe", errno)
        }
        signalReadFD = pipeFDs[0]
        signalWriteFD = pipeFDs[1]
        for fd in pipeFDs {
            _ = fcntl(fd, F_SETFD, FD_CLOEXEC)
            let flags = fcntl(fd, F_GETFL, 0)
            if flags >= 0 {
                _ = fcntl(fd, F_SETFL, flags | O_NONBLOCK)
            }
        }
        helperSocketSignalWriteFD = signalWriteFD
        let handler: @convention(c) (Int32) -> Void = { _ in
            let fd = helperSocketSignalWriteFD
            if fd >= 0 {
                var byte: UInt8 = 1
                _ = Darwin.write(fd, &byte, 1)
            }
        }
        oldSIGINT = Darwin.signal(SIGINT, handler)
        oldSIGTERM = Darwin.signal(SIGTERM, handler)
        signalsInstalled = true
    }

    private func acquireLock(path: String, uid: uid_t) throws -> Int32 {
        let lockPath = path + ".lock"
        let fd = open(
            lockPath,
            O_RDWR | O_CREAT | O_CLOEXEC | O_NOFOLLOW,
            mode_t(0o600)
        )
        guard fd >= 0 else {
            throw HelperSocketError.system("open(\(lockPath))", errno)
        }
        var info = stat()
        guard fstat(fd, &info) == 0 else {
            let code = errno
            _ = close(fd)
            throw HelperSocketError.system("fstat(\(lockPath))", code)
        }
        guard (info.st_mode & S_IFMT) == S_IFREG, info.st_uid == uid else {
            _ = close(fd)
            throw HelperSocketError.parentDirectoryRejected(lockPath)
        }
        if (info.st_mode & 0o777) != 0o600 {
            guard fchmod(fd, 0o600) == 0,
                  fstat(fd, &info) == 0,
                  (info.st_mode & 0o777) == 0o600 else {
                _ = close(fd)
                throw HelperSocketError.parentDirectoryRejected(lockPath)
            }
        }
        if flock(fd, LOCK_EX | LOCK_NB) != 0 {
            let code = errno
            _ = close(fd)
            if code == EWOULDBLOCK || code == EAGAIN {
                throw HelperSocketError.anotherInstanceRunning
            }
            throw HelperSocketError.system("flock(\(lockPath))", code)
        }
        return fd
    }

    private func removeStaleSocketIfNeeded(path: String, uid: uid_t) throws {
        var info = stat()
        if lstat(path, &info) != 0 {
            if errno == ENOENT { return }
            throw HelperSocketError.system("lstat(\(path))", errno)
        }
        try HelperSocketPathPrep.validateExistingSocketStat(&info, path: path, uid: uid)
        let original = SocketInodeIdentity(device: info.st_dev, inode: info.st_ino, uid: info.st_uid)

        let probe = socket(AF_UNIX, SOCK_STREAM, 0)
        guard probe >= 0 else { throw HelperSocketError.system("socket", errno) }
        defer { _ = close(probe) }
        _ = fcntl(probe, F_SETFD, FD_CLOEXEC)
        let probeFlags = fcntl(probe, F_GETFL, 0)
        if probeFlags >= 0 {
            _ = fcntl(probe, F_SETFL, probeFlags | O_NONBLOCK)
        }
        let address = try unixAddress(for: path)
        let connectResult = withUnsafePointer(to: address) { pointer -> Int32 in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockaddrPointer in
                Darwin.connect(probe, sockaddrPointer, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }

        var stale = false
        if connectResult == 0 {
            throw HelperSocketError.socketInUse
        }
        let connectErrno = errno
        if connectErrno == ECONNREFUSED || connectErrno == ENOENT {
            stale = true
        } else if connectErrno == EINPROGRESS {
            var pollDescriptor = pollfd(fd: probe, events: Int16(POLLOUT), revents: 0)
            let pollResult = Darwin.poll(&pollDescriptor, 1, 100)
            if pollResult <= 0 {
                throw HelperSocketError.socketInUse
            }
            var socketError: Int32 = 0
            var length = socklen_t(MemoryLayout<Int32>.size)
            _ = getsockopt(probe, SOL_SOCKET, SO_ERROR, &socketError, &length)
            if socketError == 0 {
                throw HelperSocketError.socketInUse
            }
            if socketError == ECONNREFUSED || socketError == ENOENT {
                stale = true
            } else {
                throw HelperSocketError.existingSocketRejected(
                    "cannot probe existing socket at \(path): errno \(socketError)"
                )
            }
        } else if connectErrno == EAGAIN || connectErrno == EWOULDBLOCK {
            throw HelperSocketError.socketInUse
        } else {
            throw HelperSocketError.existingSocketRejected(
                "cannot probe existing socket at \(path): errno \(connectErrno)"
            )
        }
        guard stale else { return }

        var current = stat()
        guard lstat(path, &current) == 0 else {
            if errno == ENOENT { return }
            throw HelperSocketError.system("lstat(\(path))", errno)
        }
        try HelperSocketPathPrep.validateExistingSocketStat(&current, path: path, uid: uid)
        guard current.st_dev == original.device,
              current.st_ino == original.inode,
              current.st_uid == uid else {
            throw HelperSocketError.existingSocketRejected(
                "socket path changed while checking for a stale socket"
            )
        }
        if unlink(path) != 0, errno != ENOENT {
            throw HelperSocketError.system("unlink(\(path))", errno)
        }
        diagnostics("removed stale socket path=\(path)")
    }

    private func removeBoundSocketIfUnchanged(identity: SocketInodeIdentity) {
        var info = stat()
        guard lstat(socketPath, &info) == 0 else { return }
        guard (info.st_mode & S_IFMT) == S_IFSOCK,
              info.st_uid == identity.uid,
              info.st_dev == identity.device,
              info.st_ino == identity.inode else {
            diagnostics("socket cleanup skipped: bound inode no longer matches path")
            return
        }
        if unlink(socketPath) != 0, errno != ENOENT {
            diagnostics("socket unlink failed errno=\(errno)")
        }
    }

    private func unixAddress(for path: String) throws -> sockaddr_un {
        let pathBytes = Array(path.utf8CString)
        var address = sockaddr_un()
        guard pathBytes.count <= MemoryLayout.size(ofValue: address.sun_path) else {
            throw HelperSocketError.socketPathTooLong
        }
        address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        address.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &address.sun_path) { raw in
            pathBytes.withUnsafeBytes { source in
                raw.baseAddress?.copyMemory(
                    from: source.baseAddress!,
                    byteCount: pathBytes.count
                )
            }
        }
        return address
    }

    private func setNoSigPipe(_ fd: Int32) {
        var one: Int32 = 1
        _ = setsockopt(
            fd,
            SOL_SOCKET,
            SO_NOSIGPIPE,
            &one,
            socklen_t(MemoryLayout<Int32>.size)
        )
    }

    // MARK: event loop

    private enum PollRole {
        case listener
        case signal
        case client(Int32)
    }

    private enum FlushOutcome {
        case empty
        case blocked
        case closed
    }

    private func eventLoop() -> Int32 {
        let signalFD = handleSignals ? signalReadFD : -1
        var stopReason: StopReason?

        while stopReason == nil {
            var pollDescriptors: [pollfd] = []
            var roles: [PollRole] = []

            pollDescriptors.append(pollfd(fd: listenerFD, events: Int16(POLLIN), revents: 0))
            roles.append(.listener)
            if signalFD >= 0 {
                pollDescriptors.append(pollfd(fd: signalFD, events: Int16(POLLIN), revents: 0))
                roles.append(.signal)
            }
            for fd in clients.keys.sorted() {
                guard let client = clients[fd] else { continue }
                var events: Int16 = 0
                if !client.readClosed { events |= Int16(POLLIN) }
                if !client.pending.isEmpty { events |= Int16(POLLOUT) }
                if events == 0 { events = Int16(POLLIN) }
                pollDescriptors.append(pollfd(fd: fd, events: events, revents: 0))
                roles.append(.client(fd))
            }

            let pollResult = Darwin.poll(
                &pollDescriptors,
                nfds_t(pollDescriptors.count),
                250
            )
            if pollResult < 0 {
                if errno == EINTR { continue }
                diagnostics("socket poll failed errno=\(errno)")
                return 1
            }
            if pollResult == 0 { continue }

            for (index, role) in roles.enumerated() where pollDescriptors[index].revents != 0 {
                if case .signal = role, pollDescriptors[index].revents & Int16(POLLIN) != 0 {
                    drainSignalPipe()
                    stopReason = .signal
                    break
                }
            }
            if stopReason != nil { break }

            for (index, role) in roles.enumerated() {
                let revents = pollDescriptors[index].revents
                guard revents != 0 else { continue }
                switch role {
                case .signal:
                    continue
                case .listener:
                    if revents & Int16(POLLIN) != 0 {
                        acceptClients()
                    }
                case .client(let fd):
                    if revents & Int16(POLLERR) != 0 {
                        closeClient(fd)
                        continue
                    }
                    if revents & Int16(POLLIN | POLLHUP) != 0 {
                        if readClient(fd) {
                            stopReason = .shutdown
                            break
                        }
                    }
                    if clients[fd] != nil, revents & Int16(POLLOUT) != 0 {
                        flushClient(fd)
                    }
                }
                if stopReason != nil { break }
            }
        }

        if stopReason == .shutdown {
            flushPendingBeforeShutdown()
            diagnostics("socket stopped reason=shutdown")
        } else if stopReason == .signal {
            diagnostics("socket stopped reason=signal")
        }
        return 0
    }

    private func acceptClients() {
        while true {
            let fd = accept(listenerFD, nil, nil)
            if fd < 0 {
                let code = errno
                if code == EINTR { continue }
                if code == EAGAIN || code == EWOULDBLOCK { return }
                diagnostics("socket accept failed errno=\(code)")
                return
            }
            var peerUID: uid_t = 0
            var peerGID: gid_t = 0
            guard getpeereid(fd, &peerUID, &peerGID) == 0 else {
                let code = errno
                _ = close(fd)
                diagnostics("socket rejected client: getpeereid failed errno=\(code)")
                continue
            }
            guard HelperSocketSecurity.peerAllowed(uid: peerUID, expectedUID: geteuid()) else {
                _ = close(fd)
                diagnostics("socket rejected client: peer uid mismatch")
                continue
            }
            guard clients.count < maxClients else {
                _ = close(fd)
                diagnostics("socket rejected client: connection limit \(maxClients) reached")
                continue
            }
            guard configureClientSocket(fd) else {
                _ = close(fd)
                diagnostics("socket rejected client: unable to configure connection")
                continue
            }
            clients[fd] = ClientState(
                fd: fd,
                framer: LineFramer(maxLineBytes: helperMaxLineBytes),
                pending: PendingWriteBuffer(),
                readClosed: false,
                closeAfterWrite: false,
                pendingOverflow: false
            )
            diagnostics("socket client connected active=\(clients.count)")
        }
    }

    private func configureClientSocket(_ fd: Int32) -> Bool {
        _ = fcntl(fd, F_SETFD, FD_CLOEXEC)
        setNoSigPipe(fd)
        let flags = fcntl(fd, F_GETFL, 0)
        guard flags >= 0 else { return false }
        return fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0
    }

    private func drainSignalPipe() {
        guard signalReadFD >= 0 else { return }
        var byte: UInt8 = 0
        while Darwin.read(signalReadFD, &byte, 1) > 0 {}
    }

    /// Returns true when a shutdown/bye reply was produced.
    private func readClient(_ fd: Int32) -> Bool {
        guard var client = clients[fd] else { return false }
        var buffer = [UInt8](repeating: 0, count: 65_536)
        let received = Darwin.recv(fd, &buffer, buffer.count, 0)
        var framedLines: [FramedLine] = []
        if received > 0 {
            framedLines = client.framer.feed(Array(buffer[0..<received]))
        } else if received == 0 {
            framedLines = client.framer.finish()
            client.readClosed = true
            client.closeAfterWrite = true
        } else {
            let code = errno
            if code == EINTR || code == EAGAIN || code == EWOULDBLOCK {
                clients[fd] = client
                return false
            }
            client.readClosed = true
            client.closeAfterWrite = true
        }

        var shutdownRequested = false
        for framed in framedLines {
            if process(framed, into: &client) {
                shutdownRequested = true
            }
        }
        if client.pendingOverflow {
            diagnostics("socket closed client: write buffer limit exceeded")
            closeClient(fd)
            return shutdownRequested
        }
        if client.pending.isEmpty && client.readClosed {
            closeClient(fd)
            return shutdownRequested
        }
        clients[fd] = client
        return shutdownRequested
    }

    private func process(_ framed: FramedLine, into client: inout ClientState) -> Bool {
        let outcome: SessionOutcome?
        switch framed {
        case .line(let data):
            outcome = session.handleLine(data)
        case .oversized:
            outcome = session.handleOversizedLine()
        }
        guard let outcome else { return false }
        var payload = outcome.enclosedReply.encodedLine()
        payload.append(0x0A)
        if client.pending.count + payload.count > Self.maxPendingWriteBytes {
            client.pendingOverflow = true
        } else {
            client.pending.append(payload)
        }
        if case .shutdown = outcome { return true }
        return false
    }

    private func flushClient(_ fd: Int32) {
        guard var client = clients[fd] else { return }
        switch flushPending(&client) {
        case .blocked:
            clients[fd] = client
        case .closed:
            closeClient(fd)
        case .empty:
            if client.readClosed || client.closeAfterWrite {
                closeClient(fd)
            } else {
                clients[fd] = client
            }
        }
    }

    private func flushPending(_ client: inout ClientState) -> FlushOutcome {
        while !client.pending.isEmpty {
            let sent = client.pending.withUnsafeChunk { pointer, count -> Int in
                Darwin.send(client.fd, pointer, count, 0)
            }
            if sent > 0 {
                client.pending.consume(sent)
            } else if sent == 0 {
                return .closed
            } else {
                let code = errno
                if code == EINTR { continue }
                if code == EAGAIN || code == EWOULDBLOCK { return .blocked }
                return .closed
            }
        }
        return .empty
    }

    private func flushPendingBeforeShutdown() {
        let deadline = Date().addingTimeInterval(1.0)
        while Date() < deadline {
            let pendingFDs = clients
                .filter { !$0.value.pending.isEmpty }
                .map(\.key)
                .sorted()
            if pendingFDs.isEmpty { break }
            var pollDescriptors = pendingFDs.map {
                pollfd(fd: $0, events: Int16(POLLOUT), revents: 0)
            }
            let remainingMs = Int32(max(1, min(50, deadline.timeIntervalSinceNow * 1000)))
            let pollResult = Darwin.poll(&pollDescriptors, nfds_t(pollDescriptors.count), remainingMs)
            if pollResult < 0 {
                if errno == EINTR { continue }
                break
            }
            if pollResult == 0 { continue }
            for (index, descriptor) in pollDescriptors.enumerated()
            where descriptor.revents != 0 {
                let fd = pendingFDs[index]
                guard var client = clients[fd] else { continue }
                switch flushPending(&client) {
                case .blocked:
                    clients[fd] = client
                case .closed, .empty:
                    closeClient(fd)
                }
            }
        }
        for fd in Array(clients.keys) {
            closeClient(fd)
        }
    }

    private func closeClient(_ fd: Int32) {
        if clients.removeValue(forKey: fd) != nil {
            _ = Darwin.close(fd)
            diagnostics("socket client closed active=\(clients.count)")
        }
    }

    private static func describe(_ error: Error) -> String {
        if let localized = error as? LocalizedError, let description = localized.errorDescription {
            return description
        }
        return String(describing: error)
    }
}
