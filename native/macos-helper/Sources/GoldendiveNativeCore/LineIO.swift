import Foundation

/// Hard maximum request line length (excluding the newline terminator): 1 MiB.
public let helperMaxLineBytes = 1_048_576

public enum FramedLine: Equatable {
    case line(Data)
    case oversized
}

/// Splits a byte stream into newline-delimited lines with a hard per-line byte limit.
/// Oversized lines are dropped until the next newline and reported once.
public struct LineFramer {
    private let maxLineBytes: Int
    private var buffer = Data()
    private var discarding = false

    public init(maxLineBytes: Int = helperMaxLineBytes) {
        self.maxLineBytes = maxLineBytes
    }

    public mutating func feed(_ bytes: [UInt8]) -> [FramedLine] {
        var output: [FramedLine] = []
        var start = 0
        while start < bytes.count {
            if let newline = bytes[start...].firstIndex(of: 0x0A) {
                appendSegment(bytes[start..<newline])
                output.append(consumeLine())
                start = newline + 1
            } else {
                appendSegment(bytes[start...])
                start = bytes.count
            }
        }
        return output
    }

    public mutating func finish() -> [FramedLine] {
        var output: [FramedLine] = []
        if discarding {
            discarding = false
            buffer.removeAll(keepingCapacity: false)
            output.append(.oversized)
        } else if !buffer.isEmpty {
            output.append(.line(buffer))
            buffer = Data()
        }
        return output
    }

    private mutating func appendSegment(_ slice: ArraySlice<UInt8>) {
        guard !slice.isEmpty, !discarding else { return }
        if buffer.count + slice.count > maxLineBytes {
            buffer.removeAll(keepingCapacity: false)
            discarding = true
        } else {
            buffer.append(contentsOf: slice)
        }
    }

    private mutating func consumeLine() -> FramedLine {
        if discarding {
            discarding = false
            buffer.removeAll(keepingCapacity: false)
            return .oversized
        }
        let line = buffer
        buffer = Data()
        return .line(line)
    }
}

/// Reads framed lines from a file handle (stdin in the executable).
///
/// Uses POSIX `read(2)` on the file descriptor instead of `FileHandle.read(upToCount:)`,
/// because the latter blocks on pipes until the requested byte count or EOF, which
/// would deadlock interactive JSONL request/response exchanges.
public final class LineReader {
    private let handle: FileHandle
    private let chunkSize: Int
    private var framer: LineFramer
    private var queued: [FramedLine] = []
    private var queueIndex = 0
    private var reachedEOF = false
    private var readBuffer: [UInt8]

    public private(set) var failed = false
    public var onError: ((String) -> Void)?

    public init(
        handle: FileHandle = .standardInput,
        maxLineBytes: Int = helperMaxLineBytes,
        chunkSize: Int = 65_536
    ) {
        self.handle = handle
        self.chunkSize = max(1, chunkSize)
        self.framer = LineFramer(maxLineBytes: maxLineBytes)
        self.readBuffer = [UInt8](repeating: 0, count: self.chunkSize)
    }

    public func next() -> FramedLine? {
        while true {
            if queueIndex < queued.count {
                let item = queued[queueIndex]
                queueIndex += 1
                if queueIndex == queued.count {
                    queued.removeAll(keepingCapacity: true)
                    queueIndex = 0
                }
                return item
            }
            if reachedEOF { return nil }

            let count = readBuffer.withUnsafeMutableBytes { buffer in
                read(handle.fileDescriptor, buffer.baseAddress, chunkSize)
            }
            if count > 0 {
                queued.append(contentsOf: framer.feed(Array(readBuffer[0..<count])))
            } else if count == 0 {
                reachedEOF = true
                queued.append(contentsOf: framer.finish())
            } else if errno == EINTR {
                continue
            } else {
                let code = errno
                failed = true
                onError?("stdin read failed: errno \(code) (\(String(cString: strerror(code))))")
                reachedEOF = true
                queued.append(contentsOf: framer.finish())
            }
        }
    }
}

/// Writes JSONL records to stdout (protocol-only) or diagnostics to stderr.
public struct LineWriter {
    private let handle: FileHandle
    private let onError: ((String) -> Void)?

    public init(handle: FileHandle = .standardOutput, onError: ((String) -> Void)? = nil) {
        self.handle = handle
        self.onError = onError
    }

    @discardableResult
    public func writeLine(_ data: Data) -> Bool {
        var payload = data
        payload.append(0x0A)
        do {
            try handle.write(contentsOf: payload)
            return true
        } catch {
            onError?("stdout write failed: \(error)")
            return false
        }
    }
}
