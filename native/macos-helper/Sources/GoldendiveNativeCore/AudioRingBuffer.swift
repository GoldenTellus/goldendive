import Foundation

/// Pure PCM16 conversion/resampling helpers shared by capture, playback and tests.
///
/// All conversions are deterministic and never touch audio hardware. The
/// resampler is linear interpolation (adequate for 48 kHz → 24 kHz streams in
/// the helper; see README for the anti-aliasing limitation).
public enum PCMConversion {
    public static func samplesPerFrame(sampleRateHz: UInt32, frameMs: UInt32) -> Int {
        AudioFormat(sampleRateHz: sampleRateHz).samplesPerFrame(frameMs: frameMs)
    }

    /// Downmix one or more float32 channels to mono by averaging available channels.
    public static func monoFloat(fromChannels channels: [[Float]]) -> [Float] {
        let nonEmpty = channels.filter { !$0.isEmpty }
        guard let longest = nonEmpty.max(by: { $0.count < $1.count }) else { return [] }
        if nonEmpty.count == 1 { return nonEmpty[0] }
        var out = [Float](repeating: 0, count: longest.count)
        for index in 0..<longest.count {
            var sum: Float = 0
            var count = 0
            for channel in nonEmpty where index < channel.count {
                sum += channel[index]
                count += 1
            }
            out[index] = count > 0 ? sum / Float(count) : 0
        }
        return out
    }

    /// Convert mono float samples in `[-1, 1]` to PCM16 with clamping; NaN/inf become 0.
    public static func pcm16(fromMonoFloat samples: [Float]) -> [Int16] {
        samples.map { value in
            guard value.isFinite else { return 0 }
            let clamped = max(-1.0, min(1.0, Double(value)))
            let scaled = (clamped * 32_767.0).rounded()
            return Int16(max(-32_768.0, min(32_767.0, scaled)))
        }
    }

    public static func pcm16(fromChannels channels: [[Float]]) -> [Int16] {
        pcm16(fromMonoFloat: monoFloat(fromChannels: channels))
    }

    public static func floatSamples(fromPCM16 samples: [Int16]) -> [Float] {
        samples.map { Float($0) / 32_768.0 }
    }

    /// Decode little-endian PCM16 bytes; a trailing odd byte is ignored.
    public static func samplesFromPCM16LE(_ data: Data) -> [Int16] {
        let count = data.count / 2
        guard count > 0 else { return [] }
        var out = [Int16](repeating: 0, count: count)
        data.withUnsafeBytes { raw in
            let bytes = raw.bindMemory(to: UInt8.self)
            for index in 0..<count {
                let low = UInt16(bytes[index * 2])
                let high = UInt16(bytes[index * 2 + 1]) << 8
                out[index] = Int16(bitPattern: low | high)
            }
        }
        return out
    }

    public static func pcm16LE(from samples: [Int16]) -> Data {
        var data = Data(capacity: samples.count * 2)
        for sample in samples {
            let value = UInt16(bitPattern: sample)
            data.append(UInt8(value & 0x00FF))
            data.append(UInt8((value >> 8) & 0x00FF))
        }
        return data
    }

    /// Linear-interpolation resampler for float samples.
    public static func resampleFloat(
        _ samples: [Float], from sourceRate: UInt32, to targetRate: UInt32
    ) -> [Float] {
        guard sourceRate > 0, targetRate > 0, !samples.isEmpty else { return [] }
        if sourceRate == targetRate { return samples }
        let ratio = Double(targetRate) / Double(sourceRate)
        let outCount = max(1, Int((Double(samples.count) * ratio).rounded()))
        var out = [Float](repeating: 0, count: outCount)
        let lastIndex = samples.count - 1
        let step = Double(sourceRate) / Double(targetRate)
        for index in 0..<outCount {
            let position = Double(index) * step
            if position >= Double(lastIndex) {
                out[index] = samples[lastIndex]
                continue
            }
            let lower = Int(position)
            let fraction = Float(position - Double(lower))
            let a = samples[lower]
            let b = samples[min(lower + 1, lastIndex)]
            out[index] = a + (b - a) * fraction
        }
        return out
    }

    /// Linear-interpolation resampler for PCM16 samples.
    public static func resample(
        _ samples: [Int16], from sourceRate: UInt32, to targetRate: UInt32
    ) -> [Int16] {
        guard sourceRate > 0, targetRate > 0, !samples.isEmpty else { return [] }
        if sourceRate == targetRate { return samples }
        let ratio = Double(targetRate) / Double(sourceRate)
        let outCount = max(1, Int((Double(samples.count) * ratio).rounded()))
        var out = [Int16](repeating: 0, count: outCount)
        let lastIndex = samples.count - 1
        let step = Double(sourceRate) / Double(targetRate)
        for index in 0..<outCount {
            let position = Double(index) * step
            if position >= Double(lastIndex) {
                out[index] = samples[lastIndex]
                continue
            }
            let lower = Int(position)
            let fraction = position - Double(lower)
            let a = Double(samples[lower])
            let b = Double(samples[min(lower + 1, lastIndex)])
            let value = (a + (b - a) * fraction).rounded()
            out[index] = Int16(max(-32_768.0, min(32_767.0, value)))
        }
        return out
    }
}

/// Outcome of pushing into a bounded frame queue.
public enum QueuePushOutcome: Equatable, Sendable {
    case accepted
    case droppedOldest
    case droppedNewest
    case rejectedFull
}

public enum QueueOverflowPolicy: String, Equatable, Sendable {
    /// Evict the oldest buffered frame so capture keeps the newest audio.
    case dropOldest = "drop_oldest"
    /// Drop the incoming frame when the queue is full.
    case dropNewest = "drop_newest"
    /// Reject the incoming frame and report it to the caller (playback).
    case reject
}

/// Bounded FIFO frame queue with explicit overflow/backpressure policy.
/// Not thread-safe on its own; services protect it with a lock.
public struct BoundedFrameQueue<Element> {
    public let capacity: Int
    public let policy: QueueOverflowPolicy
    private var storage: [Element] = []
    public private(set) var droppedCount: Int = 0
    public private(set) var rejectedCount: Int = 0

    public init(capacity: Int, policy: QueueOverflowPolicy = .dropOldest) {
        self.capacity = max(0, capacity)
        self.policy = policy
    }

    public var count: Int { storage.count }
    public var isEmpty: Bool { storage.isEmpty }
    public var isFull: Bool { storage.count >= capacity }
    /// Snapshot of buffered elements in FIFO order (for status/drain accounting).
    public var elements: [Element] { storage }

    public func peek() -> Element? { storage.first }

    public mutating func push(_ element: Element) -> QueuePushOutcome {
        if capacity <= 0 {
            rejectedCount += 1
            return .rejectedFull
        }
        if storage.count < capacity {
            storage.append(element)
            return .accepted
        }
        switch policy {
        case .dropOldest:
            storage.removeFirst()
            storage.append(element)
            droppedCount += 1
            return .droppedOldest
        case .dropNewest:
            droppedCount += 1
            return .droppedNewest
        case .reject:
            rejectedCount += 1
            return .rejectedFull
        }
    }

    public mutating func popFirst() -> Element? {
        guard !storage.isEmpty else { return nil }
        return storage.removeFirst()
    }

    public mutating func removeAll() -> [Element] {
        let removed = storage
        storage.removeAll(keepingCapacity: false)
        return removed
    }

    public mutating func resetCounters() {
        droppedCount = 0
        rejectedCount = 0
    }
}

/// Splits arbitrary PCM16 chunks into fixed-size frames, retaining the remainder
/// until `flush()` or the next `append(_:)`.
public struct PCMFrameAssembler: Sendable {
    public let sampleRateHz: UInt32
    public let frameSamples: Int
    private var pending: [Int16] = []
    private var nextSeq: UInt64
    private var emittedSamples: UInt64

    public init(sampleRateHz: UInt32, frameSamples: Int, nextSeq: UInt64 = 0) {
        self.sampleRateHz = sampleRateHz
        self.frameSamples = frameSamples
        self.nextSeq = nextSeq
        self.emittedSamples = nextSeq &* UInt64(max(0, frameSamples))
    }

    public var isValid: Bool {
        AudioFormat.isSupportedRate(sampleRateHz)
            && frameSamples > 0
            && frameSamples <= AudioConstants.maxFrameSamples
    }

    public var bufferedSamples: Int { pending.count }

    public mutating func append(_ samples: [Int16]) -> [AudioPcmFrame] {
        guard isValid, !samples.isEmpty else { return [] }
        pending.append(contentsOf: samples)
        guard pending.count >= frameSamples else { return [] }
        var frames: [AudioPcmFrame] = []
        while pending.count >= frameSamples {
            let slice = Array(pending.prefix(frameSamples))
            pending.removeFirst(frameSamples)
            frames.append(makeFrame(slice))
        }
        return frames
    }

    /// Emit the buffered remainder as a final (possibly shorter) frame.
    public mutating func flush() -> AudioPcmFrame? {
        guard isValid, !pending.isEmpty else { return nil }
        let slice = pending
        pending.removeAll(keepingCapacity: false)
        return makeFrame(slice)
    }

    /// Discard any partial frame and restart sequence/timestamp accounting.
    public mutating func reset(nextSeq: UInt64 = 0) {
        pending.removeAll(keepingCapacity: false)
        self.nextSeq = nextSeq
        self.emittedSamples = nextSeq &* UInt64(max(0, frameSamples))
    }

    private mutating func makeFrame(_ samples: [Int16]) -> AudioPcmFrame {
        let timestampMs = (emittedSamples * 1_000) / UInt64(sampleRateHz)
        let seq = nextSeq
        nextSeq &+= 1
        emittedSamples &+= UInt64(samples.count)
        return AudioPcmFrame(
            seq: seq, timestampMs: timestampMs, sampleRateHz: sampleRateHz, samples: samples
        )
    }
}
