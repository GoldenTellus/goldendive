import Foundation

public enum AudioPlaybackState: String, Equatable, Sendable {
    case idle
    case playing
    case failed
}

public enum AudioPlaybackEndReason: String, Equatable, Sendable {
    case completed
    case stopped
    case bargeIn = "barge_in"
    case mute
    case interrupted
    case failed
}

/// Completion/interruption notification for a playback stream. `audioEndID`
/// correlates with `gd-stt`'s `audio_end_id` events; `cancelled` is true for
/// stop/barge-in/mute/interrupt/failure.
public struct AudioPlaybackEnd: Equatable, Sendable {
    public let playID: String
    public let audioEndID: String
    public let reason: AudioPlaybackEndReason
    public let cancelled: Bool
    /// Completed: total frames in the stream. Cancelled: frames flushed unplayed.
    public let frames: Int
    public let samples: Int
    public let sampleRateHz: UInt32
}

public enum AudioPlaybackBackendEvent: Equatable, Sendable {
    case frameCompleted(token: UInt64, seq: UInt64)
    case interrupted
    case failed(String)
}

/// Playback backend (real: `AVAudioPlayerNode` + `AVAudioEngine`).
public protocol AudioPlaybackBackend: AnyObject {
    var onEvent: ((AudioPlaybackBackendEvent) -> Void)? { get set }
    var isRunning: Bool { get }
    func start(format: AudioFormat) throws
    func enqueue(_ frame: AudioPcmFrame, token: UInt64) throws
    func play() throws
    func pause()
    func stop()
    func setVolume(_ volume: Float)
}

public struct AudioPlaybackConfig: Equatable, Sendable {
    public let sampleRateHz: UInt32
    public let frameMs: UInt32
    public let maxQueueFrames: Int
    public let maxBufferedSamples: Int
    public let volume: Float

    public init(
        sampleRateHz: UInt32 = AudioConstants.defaultSampleRateHz,
        frameMs: UInt32 = AudioConstants.defaultFrameMs,
        maxQueueFrames: Int = AudioConstants.defaultPlaybackQueueFrames,
        maxBufferedSamples: Int = AudioConstants.defaultPlaybackBufferedSamples,
        volume: Float = 1.0
    ) {
        self.sampleRateHz = sampleRateHz
        self.frameMs = frameMs
        self.maxQueueFrames = maxQueueFrames
        self.maxBufferedSamples = maxBufferedSamples
        self.volume = volume
    }

    public static let `default` = AudioPlaybackConfig()
}

public struct AudioPlaybackPlayResult: Equatable, Sendable {
    public let playID: String
    public let audioEndID: String
    public let frames: Int
    public let samples: Int
    public let bytes: Int
    public let sampleRateHz: UInt32
    public let frameMs: UInt32
    public let durationMs: UInt64
    public let queuedFrames: Int
    public let queuedSamples: Int
    public let queuedBytes: Int
    public let state: AudioPlaybackState
}

public struct AudioPlaybackStopResult: Equatable, Sendable {
    public let stopped: Bool
    public let playID: String?
    public let audioEndID: String?
    public let reason: AudioPlaybackEndReason
    public let flushedFrames: Int
    public let flushedSamples: Int
    public let state: AudioPlaybackState
}

public struct AudioPlaybackMuteResult: Equatable, Sendable {
    public let muted: Bool
    public let changed: Bool
    public let stopped: Bool
    public let playID: String?
    public let audioEndID: String?
    public let flushedFrames: Int
    public let flushedSamples: Int
    public let state: AudioPlaybackState
}

public struct AudioPlaybackSnapshot: Equatable, Sendable {
    public let state: AudioPlaybackState
    public let muted: Bool
    public let volume: Float
    public let sampleRateHz: UInt32
    public let frameMs: UInt32
    public let queuedFrames: Int
    public let queuedSamples: Int
    public let queuedBytes: Int
    public let playID: String?
    public let audioEndID: String?
    public let framesPlayed: Int
    public let framesCancelled: Int
    public let playsCompleted: Int
    public let playsCancelled: Int
    public let lastEnd: AudioPlaybackEnd?
    public let lastError: String?
}

/// Thread-safe PCM16 playback queue with bounded capacity, audio-end
/// callbacks, interrupt/stop/flush, mute and barge-in cancellation semantics.
///
/// Playback is independent from capture: captured frames are never routed into
/// playback (no feedback loop), and by default the host is expected to mute or
/// barge-in speech when a new user turn starts.
public final class AudioPlaybackService: @unchecked Sendable {
    private let lock = NSRecursiveLock()
    private let backend: AudioPlaybackBackend
    private var config: AudioPlaybackConfig

    private var state: AudioPlaybackState = .idle
    private var muted = false
    private var volume: Float
    private var lastError: String?

    private var pending: [UInt64: Int] = [:]
    private var pendingFrames = 0
    private var pendingSamples = 0
    private var currentPlayID: String?
    private var currentAudioEndID: String?
    private var currentToken: UInt64 = 0
    private var nextToken: UInt64 = 1
    private var nextPlayIndex: UInt64 = 0
    private var nextSeq: UInt64 = 0
    private var nextSampleOffset: UInt64 = 0
    private var playFramesTotal = 0
    private var playSamplesTotal = 0
    private var activeRate: UInt32 = AudioConstants.defaultSampleRateHz
    private var activeFrameMs: UInt32 = AudioConstants.defaultFrameMs
    private var batchDepth = 0

    private var framesPlayed = 0
    private var framesCancelled = 0
    private var playsCompleted = 0
    private var playsCancelled = 0
    private var lastEnd: AudioPlaybackEnd?

    /// Audio-end callback (finish, stop, barge-in, mute, interrupt, failure).
    public var onAudioEnd: ((AudioPlaybackEnd) -> Void)?
    /// Error observer for backend failures.
    public var onError: ((AudioError) -> Void)?
    /// State-transition observer.
    public var onStateChange: ((AudioPlaybackState) -> Void)?

    public init(
        backend: AudioPlaybackBackend? = nil,
        config: AudioPlaybackConfig = .default
    ) {
        let resolvedBackend = backend ?? AVAudioPlaybackBackend()
        self.backend = resolvedBackend
        self.config = config
        self.volume = max(0, min(1, config.volume))
        self.activeRate = config.sampleRateHz
        self.activeFrameMs = config.frameMs
        resolvedBackend.onEvent = { [weak self] event in
            self?.handleBackendEvent(event)
        }
    }

    public var isMuted: Bool {
        lock.lock()
        defer { lock.unlock() }
        return muted
    }

    public var currentState: AudioPlaybackState {
        lock.lock()
        defer { lock.unlock() }
        return state
    }

    /// Enqueue a bounded PCM16 payload as fixed frames. While a stream is
    /// active the sample rate must match; overflow fails with `busy` (reject
    /// policy, no silent truncation).
    public func play(
        samples: [Int16], sampleRateHz: UInt32, frameMs requestedFrameMs: UInt32? = nil
    ) throws -> AudioPlaybackPlayResult {
        lock.lock()
        defer { lock.unlock() }
        try validateConfigLocked()
        guard AudioFormat.isSupportedRate(sampleRateHz) else {
            throw AudioError.invalidArgs(
                "sample_rate must be between \(AudioConstants.minSampleRateHz) and "
                    + "\(AudioConstants.maxSampleRateHz) Hz"
            )
        }
        guard !samples.isEmpty else {
            throw AudioError.invalidArgs("pcm is empty")
        }
        let frameMs = requestedFrameMs ?? config.frameMs
        guard frameMs >= 1, frameMs <= AudioConstants.maxFrameMs else {
            throw AudioError.invalidArgs(
                "frame_ms must be between 1 and \(AudioConstants.maxFrameMs)"
            )
        }
        let format = AudioFormat(sampleRateHz: sampleRateHz)
        let frameSamples = format.samplesPerFrame(frameMs: frameMs)
        guard frameSamples > 0 else {
            throw AudioError.invalidArgs(
                "frame_ms \(frameMs) produces an unsupported frame at \(sampleRateHz) Hz"
            )
        }
        if muted {
            throw AudioError.denied("audio output is muted")
        }
        if state == .playing {
            guard sampleRateHz == activeRate else {
                throw AudioError.busy(
                    "audio playback is active at \(activeRate) Hz; stop before changing sample rate"
                )
            }
        }
        let frameCount = (samples.count + frameSamples - 1) / frameSamples
        let existingFrames = state == .playing ? pendingFrames : 0
        let existingSamples = state == .playing ? pendingSamples : 0
        guard existingFrames + frameCount <= config.maxQueueFrames else {
            throw AudioError.busy(
                "playback queue is full (\(config.maxQueueFrames) frames)"
            )
        }
        guard existingSamples + samples.count <= config.maxBufferedSamples else {
            throw AudioError.busy(
                "playback queue is full (\(config.maxBufferedSamples) samples)"
            )
        }

        let startingNewStream = state != .playing
        if startingNewStream {
            let index = nextPlayIndex
            nextPlayIndex &+= 1
            currentPlayID = "play-\(index)"
            currentAudioEndID = "audioend-\(index)"
            currentToken = nextToken
            nextToken &+= 1
            nextSeq = 0
            nextSampleOffset = 0
            playFramesTotal = 0
            playSamplesTotal = 0
            activeRate = sampleRateHz
            activeFrameMs = frameMs
            pending.removeAll(keepingCapacity: false)
            pendingFrames = 0
            pendingSamples = 0
            lastError = nil
            do {
                try backend.start(format: format)
            } catch {
                let mapped = mapBackendError(error, prefix: "audio playback failed to start")
                state = .failed
                lastError = mapped.helperError().message
                clearActivePlayLocked()
                onError?(mapped)
                onStateChange?(.failed)
                throw mapped
            }
        }

        guard let playID = currentPlayID, let audioEndID = currentAudioEndID else {
            throw AudioError.failed("audio playback state is inconsistent")
        }
        let token = currentToken
        batchDepth += 1
        defer { batchDepth -= 1 }

        var scheduledInBatch = 0
        var offset = 0
        while offset < samples.count {
            let end = min(offset + frameSamples, samples.count)
            let slice = Array(samples[offset..<end])
            let frame = AudioPcmFrame(
                seq: nextSeq,
                timestampMs: (nextSampleOffset * 1_000) / UInt64(sampleRateHz),
                sampleRateHz: sampleRateHz,
                samples: slice,
                token: token
            )
            pending[frame.seq] = slice.count
            pendingFrames += 1
            pendingSamples += slice.count
            do {
                try backend.enqueue(frame, token: token)
            } catch {
                let mapped = mapBackendError(error, prefix: "audio playback enqueue failed")
                let hadAudio = playFramesTotal + scheduledInBatch > 0
                backend.stop()
                let end = cancelActiveLocked(reason: .failed, cancelled: true, includeAllPendingAsFlushed: true)
                state = .failed
                lastError = mapped.helperError().message
                onError?(mapped)
                onStateChange?(.failed)
                if hadAudio, let end { onAudioEnd?(end) }
                throw mapped
            }
            scheduledInBatch += 1
            nextSeq &+= 1
            nextSampleOffset &+= UInt64(slice.count)
            playFramesTotal += 1
            playSamplesTotal += slice.count
            offset = end
        }

        if pendingFrames > 0 {
            do {
                try backend.play()
            } catch {
                let mapped = mapBackendError(error, prefix: "audio playback failed to start")
                backend.stop()
                let end = cancelActiveLocked(reason: .failed, cancelled: true, includeAllPendingAsFlushed: true)
                state = .failed
                lastError = mapped.helperError().message
                onError?(mapped)
                onStateChange?(.failed)
                if let end { onAudioEnd?(end) }
                throw mapped
            }
        }
        if state != .playing, pendingFrames > 0 {
            state = .playing
            onStateChange?(.playing)
        }
        if pendingFrames == 0, batchDepth == 1 {
            // All frames completed synchronously inside enqueue (fake backends).
            finalizeCompletedLocked()
        }
        let queuedBytes = pendingSamples * (AudioConstants.bitsPerSample / 8)
        return AudioPlaybackPlayResult(
            playID: playID,
            audioEndID: audioEndID,
            frames: frameCount,
            samples: samples.count,
            bytes: samples.count * (AudioConstants.bitsPerSample / 8),
            sampleRateHz: sampleRateHz,
            frameMs: frameMs,
            durationMs: (UInt64(samples.count) * 1_000) / UInt64(sampleRateHz),
            queuedFrames: pendingFrames,
            queuedSamples: pendingSamples,
            queuedBytes: queuedBytes,
            state: state
        )
    }

    /// Stop/flush active playback with `reason` (barge-in, mute, stop). Stale
    /// frame-completion callbacks for the flushed stream are ignored.
    @discardableResult
    public func stop(reason: AudioPlaybackEndReason = .stopped) -> AudioPlaybackStopResult {
        lock.lock()
        defer { lock.unlock() }
        if state == .failed {
            state = .idle
            lastError = nil
            onStateChange?(.idle)
            return AudioPlaybackStopResult(
                stopped: false, playID: nil, audioEndID: nil, reason: reason,
                flushedFrames: 0, flushedSamples: 0, state: .idle
            )
        }
        guard state == .playing else {
            return AudioPlaybackStopResult(
                stopped: false, playID: nil, audioEndID: nil, reason: reason,
                flushedFrames: 0, flushedSamples: 0, state: state
            )
        }
        let flushedFrames = pendingFrames
        let flushedSamples = pendingSamples
        let playID = currentPlayID
        let audioEndID = currentAudioEndID
        let end = cancelActiveLocked(reason: reason, cancelled: true)
        backend.stop()
        state = .idle
        onStateChange?(.idle)
        if let end { onAudioEnd?(end) }
        return AudioPlaybackStopResult(
            stopped: true, playID: playID, audioEndID: audioEndID, reason: reason,
            flushedFrames: flushedFrames, flushedSamples: flushedSamples, state: .idle
        )
    }

    /// Mute or unmute output. Muting flushes any active stream with `.mute`;
    /// new payloads and TTS requests are rejected with `denied` while muted.
    @discardableResult
    public func setMuted(_ muted: Bool) -> AudioPlaybackMuteResult {
        lock.lock()
        defer { lock.unlock() }
        guard self.muted != muted else {
            return AudioPlaybackMuteResult(
                muted: self.muted, changed: false, stopped: false, playID: nil,
                audioEndID: nil, flushedFrames: 0, flushedSamples: 0, state: state
            )
        }
        var stopped = false
        var playID: String?
        var audioEndID: String?
        var flushedFrames = 0
        var flushedSamples = 0
        if muted {
            if state == .playing {
                stopped = true
                playID = currentPlayID
                audioEndID = currentAudioEndID
                flushedFrames = pendingFrames
                flushedSamples = pendingSamples
                let end = cancelActiveLocked(reason: .mute, cancelled: true)
                backend.stop()
                state = .idle
                onStateChange?(.idle)
                if let end { onAudioEnd?(end) }
            }
            self.muted = true
            backend.setVolume(0)
        } else {
            self.muted = false
            backend.setVolume(volume)
        }
        return AudioPlaybackMuteResult(
            muted: self.muted, changed: true, stopped: stopped, playID: playID,
            audioEndID: audioEndID, flushedFrames: flushedFrames,
            flushedSamples: flushedSamples, state: state
        )
    }

    /// Change output volume `[0, 1]` (does not unmute).
    public func setVolume(_ newVolume: Float) {
        lock.lock()
        defer { lock.unlock() }
        volume = max(0, min(1, newVolume))
        if !muted { backend.setVolume(volume) }
    }

    /// Stop/flush everything and clear transient state/counters (helper `reset`).
    public func reset() {
        lock.lock()
        defer { lock.unlock() }
        if state == .playing {
            let end = cancelActiveLocked(reason: .stopped, cancelled: true)
            backend.stop()
            if let end { onAudioEnd?(end) }
        } else {
            backend.stop()
        }
        muted = false
        volume = 1.0
        config = .default
        state = .idle
        lastError = nil
        lastEnd = nil
        pending.removeAll()
        pendingFrames = 0
        pendingSamples = 0
        currentPlayID = nil
        currentAudioEndID = nil
        framesPlayed = 0
        framesCancelled = 0
        playsCompleted = 0
        playsCancelled = 0
        nextSeq = 0
        nextSampleOffset = 0
        playFramesTotal = 0
        playSamplesTotal = 0
        activeRate = config.sampleRateHz
        activeFrameMs = config.frameMs
        backend.setVolume(volume)
        onStateChange?(.idle)
    }

    public func snapshot() -> AudioPlaybackSnapshot {
        lock.lock()
        defer { lock.unlock() }
        let queuedBytes = pendingSamples * (AudioConstants.bitsPerSample / 8)
        return AudioPlaybackSnapshot(
            state: state,
            muted: muted,
            volume: volume,
            sampleRateHz: activeRate,
            frameMs: activeFrameMs,
            queuedFrames: pendingFrames,
            queuedSamples: pendingSamples,
            queuedBytes: queuedBytes,
            playID: currentPlayID,
            audioEndID: currentAudioEndID,
            framesPlayed: framesPlayed,
            framesCancelled: framesCancelled,
            playsCompleted: playsCompleted,
            playsCancelled: playsCancelled,
            lastEnd: lastEnd,
            lastError: lastError
        )
    }

    /// Test/direct-Swift hook: inject a backend event as if it came from the
    /// audio thread (the real backend wires this to its own delegate/callback).
    public func handleBackendEvent(_ event: AudioPlaybackBackendEvent) {
        lock.lock()
        defer { lock.unlock() }
        switch event {
        case .frameCompleted(let token, let seq):
            guard state == .playing, token == currentToken else { return }
            guard let count = pending.removeValue(forKey: seq) else { return }
            pendingFrames -= 1
            pendingSamples -= count
            framesPlayed += 1
            if pendingFrames == 0, batchDepth == 0 {
                finalizeCompletedLocked()
            }
        case .interrupted:
            guard state == .playing else { return }
            let end = cancelActiveLocked(reason: .interrupted, cancelled: true)
            backend.stop()
            state = .idle
            onStateChange?(.idle)
            if let end { onAudioEnd?(end) }
        case .failed(let message):
            let sanitized = HelperText.sanitize(message, limit: 160)
            let mapped = AudioError.failed("audio playback failed: \(sanitized)")
            lastError = mapped.helperError().message
            if state == .playing {
                let end = cancelActiveLocked(reason: .failed, cancelled: true)
                backend.stop()
                onAudioEnd?(end ?? AudioPlaybackEnd(
                    playID: "", audioEndID: "", reason: .failed, cancelled: true,
                    frames: 0, samples: 0, sampleRateHz: activeRate
                ))
            }
            state = .failed
            onError?(mapped)
            onStateChange?(.failed)
        }
    }

    // MARK: - private

    private func validateConfigLocked() throws {
        guard config.maxQueueFrames >= 1,
              config.maxQueueFrames <= AudioConstants.maxPlaybackQueueFrames else {
            throw AudioError.invalidArgs(
                "playback max_queue_frames must be between 1 and "
                    + "\(AudioConstants.maxPlaybackQueueFrames)"
            )
        }
        guard config.maxBufferedSamples >= 1 else {
            throw AudioError.invalidArgs("playback max_buffered_samples must be at least 1")
        }
        guard config.volume.isFinite, config.volume >= 0, config.volume <= 1 else {
            throw AudioError.invalidArgs("playback volume must be between 0 and 1")
        }
    }

    private func finalizeCompletedLocked() {
        guard state == .playing || pendingFrames == 0,
              let playID = currentPlayID, let audioEndID = currentAudioEndID else { return }
        let end = AudioPlaybackEnd(
            playID: playID,
            audioEndID: audioEndID,
            reason: .completed,
            cancelled: false,
            frames: playFramesTotal,
            samples: playSamplesTotal,
            sampleRateHz: activeRate
        )
        playsCompleted += 1
        lastEnd = end
        clearActivePlayLocked()
        state = .idle
        onStateChange?(.idle)
        onAudioEnd?(end)
    }

    /// Remove all pending/current stream state without touching backend/state/counters
    /// beyond pending accounting. Returns the cancelled end record when a stream existed.
    private func cancelActiveLocked(
        reason: AudioPlaybackEndReason, cancelled: Bool, includeAllPendingAsFlushed: Bool = false
    ) -> AudioPlaybackEnd? {
        guard let playID = currentPlayID, let audioEndID = currentAudioEndID else {
            pending.removeAll(keepingCapacity: false)
            pendingFrames = 0
            pendingSamples = 0
            return nil
        }
        let flushedFrames = includeAllPendingAsFlushed ? max(pendingFrames, playFramesTotal) : pendingFrames
        let flushedSamples = includeAllPendingAsFlushed ? max(pendingSamples, playSamplesTotal) : pendingSamples
        let end = AudioPlaybackEnd(
            playID: playID,
            audioEndID: audioEndID,
            reason: reason,
            cancelled: cancelled,
            frames: flushedFrames,
            samples: flushedSamples,
            sampleRateHz: activeRate
        )
        if cancelled {
            playsCancelled += 1
            framesCancelled += pendingFrames
        }
        lastEnd = end
        clearActivePlayLocked()
        return end
    }

    private func clearActivePlayLocked() {
        pending.removeAll(keepingCapacity: false)
        pendingFrames = 0
        pendingSamples = 0
        currentPlayID = nil
        currentAudioEndID = nil
        currentToken &+= 1
        nextSeq = 0
        nextSampleOffset = 0
        playFramesTotal = 0
        playSamplesTotal = 0
    }

    private func mapBackendError(_ error: Error, prefix: String) -> AudioError {
        if let audio = error as? AudioError { return audio }
        let description = HelperText.sanitize(String(describing: error), limit: 160)
        return .failed("\(prefix): \(description)")
    }
}
