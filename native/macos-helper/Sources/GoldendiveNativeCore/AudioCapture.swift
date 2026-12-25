import Foundation

/// Raw input delivered by a capture backend: deinterleaved float32 channels at
/// the device's native sample rate. The capture service downmixes, resamples,
/// converts to PCM16 and assembles fixed-size frames.
public struct CapturedInputBuffer: Equatable, Sendable {
    public let channels: [[Float]]
    public let sampleRateHz: UInt32

    public init(channels: [[Float]], sampleRateHz: UInt32) {
        self.channels = channels
        self.sampleRateHz = sampleRateHz
    }
}

/// Capture configuration: mono PCM16, fixed frame duration, bounded queue.
public struct AudioCaptureConfig: Equatable, Sendable {
    public let format: AudioFormat
    public let frameMs: UInt32
    public let maxQueueFrames: Int
    public let overflowPolicy: QueueOverflowPolicy

    public init(
        format: AudioFormat = .defaultPcm,
        frameMs: UInt32 = AudioConstants.defaultFrameMs,
        maxQueueFrames: Int = AudioConstants.defaultCaptureQueueFrames,
        overflowPolicy: QueueOverflowPolicy = .dropOldest
    ) {
        self.format = format
        self.frameMs = frameMs
        self.maxQueueFrames = maxQueueFrames
        self.overflowPolicy = overflowPolicy
    }

    public static let `default` = AudioCaptureConfig()

    public var frameSamples: Int { format.samplesPerFrame(frameMs: frameMs) }

    public func validate() throws {
        try format.validate()
        guard frameMs >= 1, frameMs <= AudioConstants.maxFrameMs else {
            throw AudioError.invalidArgs(
                "frame_ms must be between 1 and \(AudioConstants.maxFrameMs)"
            )
        }
        guard frameSamples > 0 else {
            let raw = (UInt64(format.sampleRateHz) * UInt64(frameMs)) / 1_000
            if raw > UInt64(AudioConstants.maxFrameSamples) {
                throw AudioError.invalidArgs(
                    "frame size \(raw) samples at \(format.sampleRateHz) Hz / \(frameMs) ms "
                        + "exceeds max \(AudioConstants.maxFrameSamples)"
                )
            }
            throw AudioError.invalidArgs(
                "frame_ms \(frameMs) produces no samples at \(format.sampleRateHz) Hz"
            )
        }
        guard maxQueueFrames >= 1, maxQueueFrames <= AudioConstants.maxCaptureQueueFrames else {
            throw AudioError.invalidArgs(
                "max_queue_frames must be between 1 and \(AudioConstants.maxCaptureQueueFrames)"
            )
        }
    }
}

public enum AudioCaptureState: String, Equatable, Sendable {
    case idle
    case running
    case interrupted
    case failed
}

public struct AudioCaptureStats: Equatable, Sendable {
    public var framesCaptured: Int = 0
    public var framesDropped: Int = 0
    public var samplesCaptured: Int = 0
    public var bytesCaptured: Int = 0
    public var deviceChanges: Int = 0
    public var interruptions: Int = 0

    public init() {}
}

public struct AudioCaptureSnapshot: Equatable, Sendable {
    public let state: AudioCaptureState
    public let active: Bool
    public let sampleRateHz: UInt32
    public let frameMs: UInt32
    public let frameSamples: Int
    public let maxQueueFrames: Int
    public let queuedFrames: Int
    public let queuedSamples: Int
    public let queuedBytes: Int
    public let framesCaptured: Int
    public let framesDropped: Int
    public let samplesCaptured: Int
    public let bytesCaptured: Int
    public let deviceChanges: Int
    public let interruptions: Int
    public let lastError: String?
}

public struct AudioCaptureStopResult: Equatable, Sendable {
    public let stopped: Bool
    public let partialSamplesFlushed: Int
    public let snapshot: AudioCaptureSnapshot
}

public struct AudioCaptureCancelResult: Equatable, Sendable {
    public let cancelled: Bool
    public let wasActive: Bool
    public let discardedFrames: Int
    public let discardedSamples: Int
    public let discardedBytes: Int
    public let partialSamplesDiscarded: Int
    public let snapshot: AudioCaptureSnapshot
}

public struct AudioCaptureDrainResult: Equatable, Sendable {
    public let frames: [AudioPcmFrame]
    public let frameCount: Int
    public let sampleCount: Int
    public let byteCount: Int
    public let remainingFrames: Int
    public let remainingSamples: Int
    public let remainingBytes: Int
    public let snapshot: AudioCaptureSnapshot
}

/// Microphone permission preflight/request contract. Implementations must not
/// prompt from `recordPermission()`; only `requestRecordPermission` may prompt.
public protocol AudioPermissionProbing: Sendable {
    func recordPermission() -> AudioPermissionState
    func requestRecordPermission(_ completion: @escaping @Sendable (Bool) -> Void)
}

/// Audio capture backend (real: `AVAudioEngine` input tap; fake in tests).
public protocol AudioCaptureBackend: AnyObject {
    var onBuffer: ((CapturedInputBuffer) -> Void)? { get set }
    var onConfigurationChange: (() -> Void)? { get set }
    var onInterruption: ((Bool) -> Void)? { get set }
    func start(format: AudioFormat) throws
    func stop()
    var isRunning: Bool { get }
}

/// Thread-safe capture state machine: permission/session gate, PCM conversion,
/// 20 ms frame assembly, bounded queue/backpressure, stop/cancel, device-change
/// restart and interruption handling. Backend calls are made outside the
/// service lock so a real audio tap can never deadlock against stop/restart.
public final class AudioCaptureService: @unchecked Sendable {
    private let lock = NSRecursiveLock()
    private let backend: AudioCaptureBackend
    private let permission: AudioPermissionProbing
    private let session: SessionProbing?

    private var config: AudioCaptureConfig
    private var state: AudioCaptureState = .idle
    private var stats = AudioCaptureStats()
    private var queue: BoundedFrameQueue<AudioPcmFrame>
    private var assembler: PCMFrameAssembler
    private var lastError: String?

    /// Optional synchronous frame observer invoked for every frame accepted into
    /// the queue (including frames that evict the oldest one). Must not block.
    public var onFrame: ((AudioPcmFrame) -> Void)?
    /// Optional error observer for backend/interruption failures.
    public var onError: ((AudioError) -> Void)?
    /// Optional state-transition observer.
    public var onStateChange: ((AudioCaptureState) -> Void)?

    public init(
        backend: AudioCaptureBackend? = nil,
        permission: AudioPermissionProbing? = nil,
        session: SessionProbing? = nil,
        config: AudioCaptureConfig = .default
    ) {
        let resolvedBackend = backend ?? AVAudioCaptureBackend()
        let resolvedPermission = permission ?? SystemAudioPermissionProbe()
        self.backend = resolvedBackend
        self.permission = resolvedPermission
        self.session = session
        self.config = config
        self.queue = BoundedFrameQueue(
            capacity: config.maxQueueFrames, policy: config.overflowPolicy
        )
        self.assembler = PCMFrameAssembler(
            sampleRateHz: config.format.sampleRateHz, frameSamples: config.frameSamples
        )
        resolvedBackend.onBuffer = { [weak self] buffer in
            self?.consume(buffer)
        }
        resolvedBackend.onConfigurationChange = { [weak self] in
            self?.handleConfigurationChange()
        }
        resolvedBackend.onInterruption = { [weak self] began in
            self?.handleInterruption(began: began)
        }
    }

    /// Read-only TCC preflight; never prompts.
    public func permissionState() -> AudioPermissionState {
        permission.recordPermission()
    }

    public var currentState: AudioCaptureState {
        lock.lock()
        defer { lock.unlock() }
        return state
    }

    /// Start capture. Fails closed on missing permission/session lock without
    /// prompting; callers explicitly request permission via `audio.permission.request`.
    @discardableResult
    public func start(config newConfig: AudioCaptureConfig? = nil) throws -> AudioCaptureSnapshot {
        lock.lock()
        if state == .running {
            lock.unlock()
            throw AudioError.busy("audio capture is already running")
        }
        let cfg = newConfig ?? config
        do {
            try cfg.validate()
        } catch {
            lock.unlock()
            throw error
        }
        let permissionState = permission.recordPermission()
        guard permissionState.isGranted else {
            lock.unlock()
            throw AudioError.permission(permissionState.failureMessage)
        }
        if let session, let block = session.current().block {
            lock.unlock()
            throw AudioError.sessionLocked(block.message)
        }
        self.config = cfg
        self.queue = BoundedFrameQueue(capacity: cfg.maxQueueFrames, policy: cfg.overflowPolicy)
        self.assembler = PCMFrameAssembler(
            sampleRateHz: cfg.format.sampleRateHz, frameSamples: cfg.frameSamples
        )
        self.stats = AudioCaptureStats()
        self.lastError = nil
        self.state = .idle
        lock.unlock()

        do {
            try backend.start(format: cfg.format)
        } catch {
            let mapped = mapBackendError(error, prefix: "audio capture failed to start")
            lock.lock()
            state = .failed
            lastError = mapped.helperError().message
            lock.unlock()
            onError?(mapped)
            onStateChange?(.failed)
            throw mapped
        }

        lock.lock()
        state = .running
        let snapshot = snapshotLocked()
        lock.unlock()
        onStateChange?(.running)
        return snapshot
    }

    /// Stop capture, flush the partial tail as one final frame, and preserve
    /// buffered frames for a subsequent `drain`.
    @discardableResult
    public func stop() -> AudioCaptureStopResult {
        lock.lock()
        let wasActive = state == .running || state == .interrupted || state == .failed
        guard wasActive else {
            let snapshot = snapshotLocked()
            lock.unlock()
            return AudioCaptureStopResult(
                stopped: false, partialSamplesFlushed: 0, snapshot: snapshot
            )
        }
        var partial = 0
        if let frame = assembler.flush() {
            partial = frame.samples.count
            recordProducedLocked(frame)
        }
        state = .idle
        let snapshot = snapshotLocked()
        lock.unlock()
        backend.stop()
        onStateChange?(.idle)
        return AudioCaptureStopResult(
            stopped: true, partialSamplesFlushed: partial, snapshot: snapshot
        )
    }

    /// Stop capture and discard all buffered frames plus any partial frame.
    @discardableResult
    public func cancel() -> AudioCaptureCancelResult {
        lock.lock()
        let wasActive = state == .running || state == .interrupted || state == .failed
        let removed = queue.removeAll()
        let removedSamples = removed.reduce(0) { $0 + $1.samples.count }
        let partial = assembler.bufferedSamples
        assembler.reset()
        state = .idle
        lastError = nil
        let snapshot = snapshotLocked()
        lock.unlock()
        if wasActive {
            backend.stop()
            onStateChange?(.idle)
        }
        return AudioCaptureCancelResult(
            cancelled: true,
            wasActive: wasActive,
            discardedFrames: removed.count,
            discardedSamples: removedSamples,
            discardedBytes: removedSamples * (AudioConstants.bitsPerSample / 8),
            partialSamplesDiscarded: partial,
            snapshot: snapshot
        )
    }

    /// Drain up to `maxFrames` / `maxBytes` of queued PCM16 frames. A frame is
    /// never split; if the head frame alone exceeds `maxBytes`, the result is
    /// empty with `remainingFrames > 0`.
    public func drain(maxFrames: Int, maxBytes: Int) throws -> AudioCaptureDrainResult {
        guard maxFrames >= 1, maxFrames <= AudioConstants.maxCaptureQueueFrames else {
            throw AudioError.invalidArgs(
                "max_frames must be between 1 and \(AudioConstants.maxCaptureQueueFrames)"
            )
        }
        guard maxBytes >= 2, maxBytes <= AudioConstants.maxCaptureReadBytes else {
            throw AudioError.invalidArgs(
                "max_bytes must be between 2 and \(AudioConstants.maxCaptureReadBytes)"
            )
        }
        lock.lock()
        defer { lock.unlock() }
        var frames: [AudioPcmFrame] = []
        var bytes = 0
        while frames.count < maxFrames, let next = queue.peek() {
            let frameBytes = next.byteCount
            if bytes + frameBytes > maxBytes { break }
            _ = queue.popFirst()
            frames.append(next)
            bytes += frameBytes
        }
        let remaining = queue.elements
        let remainingSamples = remaining.reduce(0) { $0 + $1.samples.count }
        let samples = frames.reduce(0) { $0 + $1.samples.count }
        return AudioCaptureDrainResult(
            frames: frames,
            frameCount: frames.count,
            sampleCount: samples,
            byteCount: bytes,
            remainingFrames: remaining.count,
            remainingSamples: remainingSamples,
            remainingBytes: remainingSamples * (AudioConstants.bitsPerSample / 8),
            snapshot: snapshotLocked()
        )
    }

    /// Feed a raw backend buffer through downmix → resample → PCM16 → frame
    /// assembly. Called on the audio tap thread; returns the frames accepted
    /// into the bounded queue (useful for tests and direct Swift consumers).
    @discardableResult
    public func consume(_ buffer: CapturedInputBuffer) -> [AudioPcmFrame] {
        lock.lock()
        defer { lock.unlock() }
        guard state == .running else { return [] }
        guard buffer.sampleRateHz > 0, !buffer.channels.isEmpty else { return [] }
        var mono = PCMConversion.monoFloat(fromChannels: buffer.channels)
        guard !mono.isEmpty else { return [] }
        let targetRate = config.format.sampleRateHz
        if buffer.sampleRateHz != targetRate {
            mono = PCMConversion.resampleFloat(
                mono, from: buffer.sampleRateHz, to: targetRate
            )
        }
        let pcm = PCMConversion.pcm16(fromMonoFloat: mono)
        guard !pcm.isEmpty else { return [] }
        let produced = assembler.append(pcm)
        guard !produced.isEmpty else { return [] }
        var accepted: [AudioPcmFrame] = []
        for frame in produced {
            stats.framesCaptured += 1
            stats.samplesCaptured += frame.samples.count
            stats.bytesCaptured += frame.byteCount
            let outcome = queue.push(frame)
            switch outcome {
            case .accepted:
                accepted.append(frame)
            case .droppedOldest:
                stats.framesDropped += 1
                accepted.append(frame)
            case .droppedNewest, .rejectedFull:
                stats.framesDropped += 1
            }
        }
        if let onFrame {
            for frame in accepted { onFrame(frame) }
        }
        return accepted
    }

    /// Backend device/format change: stop and restart once with the same
    /// configuration. Failure moves the service to `.failed` (fail closed).
    public func handleConfigurationChange() {
        lock.lock()
        guard state == .running else {
            lock.unlock()
            return
        }
        let cfg = config
        state = .idle
        lock.unlock()

        backend.stop()
        do {
            try backend.start(format: cfg.format)
        } catch {
            let mapped = mapBackendError(error, prefix: "audio capture restart failed")
            lock.lock()
            state = .failed
            lastError = mapped.helperError().message
            lock.unlock()
            onError?(mapped)
            onStateChange?(.failed)
            return
        }
        lock.lock()
        stats.deviceChanges += 1
        state = .running
        lock.unlock()
    }

    /// OS interruption (screen lock / sleep). Capture stops immediately and
    /// stays `.interrupted`; it never auto-resumes — call `start()` explicitly.
    public func handleInterruption(began: Bool) {
        lock.lock()
        guard began else {
            lock.unlock()
            return
        }
        guard state == .running else {
            lock.unlock()
            return
        }
        if let frame = assembler.flush() {
            recordProducedLocked(frame)
        }
        stats.interruptions += 1
        lastError = "audio capture interrupted; call audio.capture.start to resume"
        state = .interrupted
        lock.unlock()
        backend.stop()
        onStateChange?(.interrupted)
    }

    /// Stop any active capture and clear queues/statistics (helper `reset`).
    public func reset() {
        lock.lock()
        let wasActive = state == .running || state == .interrupted || state == .failed
        _ = queue.removeAll()
        assembler.reset()
        stats = AudioCaptureStats()
        lastError = nil
        state = .idle
        config = .default
        queue = BoundedFrameQueue(
            capacity: config.maxQueueFrames, policy: config.overflowPolicy
        )
        assembler = PCMFrameAssembler(
            sampleRateHz: config.format.sampleRateHz, frameSamples: config.frameSamples
        )
        lock.unlock()
        if wasActive {
            backend.stop()
            onStateChange?(.idle)
        }
    }

    public func snapshot() -> AudioCaptureSnapshot {
        lock.lock()
        defer { lock.unlock() }
        return snapshotLocked()
    }

    // MARK: - private

    private func recordProducedLocked(_ frame: AudioPcmFrame) {
        stats.framesCaptured += 1
        stats.samplesCaptured += frame.samples.count
        stats.bytesCaptured += frame.byteCount
        let outcome = queue.push(frame)
        switch outcome {
        case .droppedOldest, .droppedNewest, .rejectedFull:
            stats.framesDropped += 1
        case .accepted:
            break
        }
    }

    private func snapshotLocked() -> AudioCaptureSnapshot {
        let elements = queue.elements
        let queuedSamples = elements.reduce(0) { $0 + $1.samples.count }
        return AudioCaptureSnapshot(
            state: state,
            active: state == .running,
            sampleRateHz: config.format.sampleRateHz,
            frameMs: config.frameMs,
            frameSamples: config.frameSamples,
            maxQueueFrames: config.maxQueueFrames,
            queuedFrames: queue.count,
            queuedSamples: queuedSamples,
            queuedBytes: queuedSamples * (AudioConstants.bitsPerSample / 8),
            framesCaptured: stats.framesCaptured,
            framesDropped: stats.framesDropped,
            samplesCaptured: stats.samplesCaptured,
            bytesCaptured: stats.bytesCaptured,
            deviceChanges: stats.deviceChanges,
            interruptions: stats.interruptions,
            lastError: lastError
        )
    }

    private func mapBackendError(_ error: Error, prefix: String) -> AudioError {
        if let audio = error as? AudioError { return audio }
        let description = HelperText.sanitize(String(describing: error), limit: 160)
        return .failed("\(prefix): \(description)")
    }
}
