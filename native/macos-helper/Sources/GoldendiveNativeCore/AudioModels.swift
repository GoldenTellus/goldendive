import Foundation

/// Bounds shared by the native audio capture/playback/TTS ops.
public enum AudioConstants {
    /// Default streaming audio rate matching the `audio_in` / `voice_out` media contract.
    public static let defaultSampleRateHz: UInt32 = 24_000
    /// Default packet duration (20 ms) matching `gd-stt` (`DEFAULT_FRAME_MS`).
    public static let defaultFrameMs: UInt32 = 20
    /// Default frame size at 24 kHz / 20 ms (480 samples).
    public static let defaultFrameSamples: Int = 480
    /// Lowest accepted sample rate for capture/playback payloads.
    public static let minSampleRateHz: UInt32 = 8_000
    /// Highest accepted sample rate (matches `gd-stt` `MAX_SAMPLE_RATE_HZ`).
    public static let maxSampleRateHz: UInt32 = 192_000
    /// Longest accepted frame duration.
    public static let maxFrameMs: UInt32 = 1_000
    /// Upper bound for a single PCM16 frame (matches `gd-stt` `MAX_FRAME_BYTES / 2`).
    public static let maxFrameSamples: Int = 96_000
    /// Conversion target channel count (mono).
    public static let channels: Int = 1
    /// Conversion target bit depth (PCM16).
    public static let bitsPerSample: Int = 16
    /// Maximum raw PCM16 payload accepted by `audio.play` (256 KiB ≈ 5.46 s at 24 kHz).
    public static let maxPlayPcmBytes: Int = 256 * 1024
    /// Maximum raw PCM16 bytes returned by one `audio.capture.read`.
    public static let maxCaptureReadBytes: Int = 512 * 1024
    /// Maximum TTS text length in Unicode scalars (matches `gd-stt` `MAX_TTS_CHARS`).
    public static let maxTtsChars: Int = 2_000
    /// Maximum bounded length for voice query text echoed in validation errors.
    public static let maxVoiceQueryChars: Int = 80
    /// Default bounded frame queue capacity for capture (64 × 20 ms ≈ 1.28 s).
    public static let defaultCaptureQueueFrames: Int = 64
    /// Maximum configurable capture queue capacity.
    public static let maxCaptureQueueFrames: Int = 4_096
    /// Default bounded frame queue capacity for playback (1024 × 20 ms ≈ 20.48 s,
    /// enough for a max-size 8 kHz payload).
    public static let defaultPlaybackQueueFrames: Int = 1_024
    /// Default bounded sample capacity for playback (10 s at 24 kHz).
    public static let defaultPlaybackBufferedSamples: Int = 24_000 * 10
    /// Maximum configurable playback queue capacity.
    public static let maxPlaybackQueueFrames: Int = 4_096
    /// Default timeout for an explicit microphone permission prompt.
    public static let defaultPermissionTimeoutMs: Int = 15_000
    /// Minimum/maximum timeout for an explicit microphone permission prompt.
    public static let minPermissionTimeoutMs: Int = 100
    public static let maxPermissionTimeoutMs: Int = 60_000
}

/// Microphone record permission states mapped from `AVCaptureDevice.authorizationStatus`.
public enum AudioPermissionState: String, Equatable, Sendable {
    case granted
    case denied
    case undetermined
    case restricted

    public var isGranted: Bool { self == .granted }

    /// Fail-closed helper message (never prompts on its own).
    public var failureMessage: String {
        switch self {
        case .granted:
            return ""
        case .denied:
            return "microphone permission is denied"
        case .restricted:
            return "microphone permission is restricted"
        case .undetermined:
            return "microphone permission has not been requested; call audio.permission.request first"
        }
    }
}

/// Errors surfaced by the native audio/playback/TTS state machines.
public enum AudioError: Error, Equatable, Sendable {
    case invalidArgs(String)
    case permission(String)
    case unsupported(String)
    case busy(String)
    case denied(String)
    case sessionLocked(String)
    case timeout(String)
    case failed(String)

    public func helperError() -> HelperOpError {
        switch self {
        case .invalidArgs(let message): return .invalidArgs(message)
        case .permission(let message): return .permission(message)
        case .unsupported(let message): return .unsupported(message)
        case .busy(let message): return .busy(message)
        case .denied(let message): return .denied(message)
        case .sessionLocked(let message): return .screenLocked(message)
        case .timeout(let message): return .timeout(message)
        case .failed(let message): return .failed(message)
        }
    }
}

/// Mono PCM16 audio format used by capture, playback and helper payloads.
public struct AudioFormat: Equatable, Sendable {
    public let sampleRateHz: UInt32
    public let channels: Int
    public let bitsPerSample: Int

    public init(
        sampleRateHz: UInt32 = AudioConstants.defaultSampleRateHz,
        channels: Int = AudioConstants.channels,
        bitsPerSample: Int = AudioConstants.bitsPerSample
    ) {
        self.sampleRateHz = sampleRateHz
        self.channels = channels
        self.bitsPerSample = bitsPerSample
    }

    public static let defaultPcm = AudioFormat()

    public static func isSupportedRate(_ rate: UInt32) -> Bool {
        rate >= AudioConstants.minSampleRateHz && rate <= AudioConstants.maxSampleRateHz
    }

    public var isValid: Bool {
        Self.isSupportedRate(sampleRateHz)
            && channels == AudioConstants.channels
            && bitsPerSample == AudioConstants.bitsPerSample
    }

    public func validate() throws {
        guard Self.isSupportedRate(sampleRateHz) else {
            throw AudioError.invalidArgs(
                "sample_rate must be between \(AudioConstants.minSampleRateHz) and "
                    + "\(AudioConstants.maxSampleRateHz) Hz"
            )
        }
        guard channels == AudioConstants.channels else {
            throw AudioError.unsupported("only mono audio is supported")
        }
        guard bitsPerSample == AudioConstants.bitsPerSample else {
            throw AudioError.unsupported("only PCM16 audio is supported")
        }
    }

    /// Samples per frame for a duration; returns 0 for invalid/oversized requests.
    public func samplesPerFrame(frameMs: UInt32) -> Int {
        guard isValid, frameMs > 0, frameMs <= AudioConstants.maxFrameMs else { return 0 }
        let samples = (UInt64(sampleRateHz) * UInt64(frameMs)) / 1_000
        guard samples > 0, samples <= UInt64(AudioConstants.maxFrameSamples) else { return 0 }
        return Int(samples)
    }

    public func frameBytes(frameMs: UInt32) -> Int {
        samplesPerFrame(frameMs: frameMs) * (AudioConstants.bitsPerSample / 8)
    }
}

/// One PCM16 mono frame with monotonic sequence and timestamp metadata.
public struct AudioPcmFrame: Equatable, Sendable {
    public let seq: UInt64
    public let timestampMs: UInt64
    public let sampleRateHz: UInt32
    public let samples: [Int16]
    public let token: UInt64

    public init(
        seq: UInt64 = 0,
        timestampMs: UInt64 = 0,
        sampleRateHz: UInt32 = AudioConstants.defaultSampleRateHz,
        samples: [Int16],
        token: UInt64 = 0
    ) {
        self.seq = seq
        self.timestampMs = timestampMs
        self.sampleRateHz = sampleRateHz
        self.samples = samples
        self.token = token
    }

    /// Validate and construct a frame; empty or oversized frames are rejected.
    public static func validated(
        seq: UInt64,
        timestampMs: UInt64,
        sampleRateHz: UInt32,
        samples: [Int16]
    ) throws -> AudioPcmFrame {
        guard AudioFormat.isSupportedRate(sampleRateHz) else {
            throw AudioError.invalidArgs(
                "sample_rate must be between \(AudioConstants.minSampleRateHz) and "
                    + "\(AudioConstants.maxSampleRateHz) Hz"
            )
        }
        guard !samples.isEmpty else {
            throw AudioError.invalidArgs("audio frame must contain at least one sample")
        }
        guard samples.count <= AudioConstants.maxFrameSamples else {
            throw AudioError.invalidArgs(
                "audio frame has \(samples.count) samples, max is \(AudioConstants.maxFrameSamples)"
            )
        }
        return AudioPcmFrame(
            seq: seq, timestampMs: timestampMs, sampleRateHz: sampleRateHz, samples: samples
        )
    }

    public var isValid: Bool {
        AudioFormat.isSupportedRate(sampleRateHz)
            && !samples.isEmpty
            && samples.count <= AudioConstants.maxFrameSamples
    }

    public func validate() throws {
        _ = try Self.validated(
            seq: seq, timestampMs: timestampMs, sampleRateHz: sampleRateHz, samples: samples
        )
    }

    public var byteCount: Int { samples.count * (AudioConstants.bitsPerSample / 8) }

    public var durationMs: UInt64 {
        guard sampleRateHz > 0 else { return 0 }
        return (UInt64(samples.count) * 1_000) / UInt64(sampleRateHz)
    }

    /// Little-endian PCM16 bytes (matches `gd-stt` `samples_to_bytes`).
    public func pcm16LE() -> Data {
        var data = Data(capacity: byteCount)
        for sample in samples {
            let value = UInt16(bitPattern: sample)
            data.append(UInt8(value & 0x00FF))
            data.append(UInt8((value >> 8) & 0x00FF))
        }
        return data
    }

    /// Normalized RMS in `[0, 1]` (0.0 for silence).
    public var rmsNormalized: Double {
        guard !samples.isEmpty else { return 0 }
        let sum = samples.reduce(0.0) { partial, sample in
            let value = Double(sample) / 32_768.0
            return partial + value * value
        }
        return (sum / Double(samples.count)).squareRoot()
    }
}
