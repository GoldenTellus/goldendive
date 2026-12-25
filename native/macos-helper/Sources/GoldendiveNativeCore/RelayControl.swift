import Darwin
import Foundation

public enum RelayControlError: Error, LocalizedError, Equatable {
    case invalidCommand
    case socketPathTooLong
    case system(String, Int32)
    case malformedReply(String)

    public var errorDescription: String? {
        switch self {
        case .invalidCommand:
            return "invalid relay control command"
        case .socketPathTooLong:
            return "relay control socket path is too long"
        case .system(let op, let code):
            return "\(op) failed: \(String(cString: strerror(code))) (\(code))"
        case .malformedReply(let reply):
            return "malformed relay control reply: \(reply)"
        }
    }
}

/// Sendable box for a parsed JSON control reply (main-thread handoff).
public struct RelayControlReply: @unchecked Sendable {
    public let raw: [String: Any]

    public init(raw: [String: Any]) {
        self.raw = raw
    }
}

/// Minimal owner-only Unix-socket client for the worker control protocol.
/// Sends one `{"cmd":"..."}` JSON line and returns the parsed reply object.
public enum RelayControlClient {
    public static func request(
        socketPath: String,
        command: String,
        timeout: TimeInterval = 2.0
    ) throws -> RelayControlReply {
        guard isValidCommand(command) else {
            throw RelayControlError.invalidCommand
        }
        let pathBytes = Array(socketPath.utf8CString)
        guard pathBytes.count <= MemoryLayout.size(ofValue: sockaddr_un().sun_path) else {
            throw RelayControlError.socketPathTooLong
        }

        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else {
            throw RelayControlError.system("socket", errno)
        }
        defer { close(fd) }

        var tv = timeval(
            tv_sec: Int(timeout),
            tv_usec: Int32((timeout - floor(timeout)) * 1_000_000)
        )
        let tvSize = socklen_t(MemoryLayout<timeval>.size)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, tvSize)
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, tvSize)

        var addr = sockaddr_un()
        addr.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        addr.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            pathBytes.withUnsafeBytes { src in
                raw.baseAddress?.copyMemory(
                    from: src.baseAddress!,
                    byteCount: pathBytes.count
                )
            }
        }
        let connectResult = withUnsafePointer(to: &addr) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                Darwin.connect(fd, sa, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard connectResult == 0 else {
            throw RelayControlError.system("connect", errno)
        }

        let payload = Array("{\"cmd\":\"\(command)\"}\n".utf8)
        var sent = 0
        while sent < payload.count {
            let n = payload.withUnsafeBytes { raw in
                Darwin.send(fd, raw.baseAddress!.advanced(by: sent), payload.count - sent, 0)
            }
            if n > 0 {
                sent += n
            } else if n < 0 && errno == EINTR {
                continue
            } else {
                throw RelayControlError.system("send", errno)
            }
        }

        var reply = Data()
        var buffer = [UInt8](repeating: 0, count: 4096)
        while reply.count < 8192 {
            let n = Darwin.recv(fd, &buffer, buffer.count, 0)
            if n > 0 {
                reply.append(contentsOf: buffer[0..<n])
                if reply.contains(0x0A) { break }
            } else if n < 0 && errno == EINTR {
                continue
            } else {
                break
            }
        }
        guard let line = String(data: reply, encoding: .utf8)?
            .split(separator: "\n", maxSplits: 1)
            .first else {
            throw RelayControlError.malformedReply("empty")
        }
        let data = Data(line.utf8)
        guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw RelayControlError.malformedReply(String(line))
        }
        return RelayControlReply(raw: object)
    }

    private static func isValidCommand(_ command: String) -> Bool {
        guard !command.isEmpty, command.utf8.count <= 64 else { return false }
        for byte in command.utf8 {
            let isAlpha = (byte >= 0x41 && byte <= 0x5A) || (byte >= 0x61 && byte <= 0x7A)
            let isDigit = byte >= 0x30 && byte <= 0x39
            let isAllowed = isAlpha || isDigit || byte == 0x20 || byte == 0x2D || byte == 0x5F
            if !isAllowed { return false }
        }
        return true
    }
}
