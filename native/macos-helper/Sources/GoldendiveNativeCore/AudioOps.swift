import Foundation

public struct AudioPermissionRequestResult: Equatable, Sendable {
    public let prompted: Bool
    public let state: AudioPermissionState
}

public struct AudioMuteResult: Equatable, Sendable {
    public let playback: AudioPlaybackMuteResult
    public let speechStopped: Bool
    public let speechUtteranceID: String?
    public let speechAudioEndID: String?
    public let speechReason: SpeechStopReason?
}

public struct AudioBargeInResult: Equatable, Sendable {
    public let playback: AudioPlaybackStopResult
    public let speech: SpeechStopResult
}

private final class PermissionResultBox: @unchecked Sendable {
    private let lock = NSLock()
    private var value: Bool?

    func set(_ granted: Bool) {
        lock.lock()
        value = granted
        lock.unlock()
    }

    func get() -> Bool? {
        lock.lock()
        defer { lock.unlock() }
        return value
    }
}

/// Coordinator for capture, playback and system speech plus the helper JSONL
/// dispatch for `audio.*` / `tts.*` ops. Authentication is enforced by
/// `HelperSession` before these handlers run.
public final class AudioService: @unchecked Sendable {
    public let permission: AudioPermissionProbing
    public let capture: AudioCaptureService
    public let playback: AudioPlaybackService
    public let speech: SpeechService

    public init(
        permission: AudioPermissionProbing? = nil,
        captureBackend: AudioCaptureBackend? = nil,
        playbackBackend: AudioPlaybackBackend? = nil,
        speechBackend: SpeechSynthesizerBackend? = nil,
        session: SessionProbing? = nil,
        captureConfig: AudioCaptureConfig = .default,
        playbackConfig: AudioPlaybackConfig = .default
    ) {
        let resolvedPermission = permission ?? SystemAudioPermissionProbe()
        self.permission = resolvedPermission
        self.capture = AudioCaptureService(
            backend: captureBackend ?? AVAudioCaptureBackend(),
            permission: resolvedPermission,
            session: session,
            config: captureConfig
        )
        self.playback = AudioPlaybackService(
            backend: playbackBackend ?? AVAudioPlaybackBackend(), config: playbackConfig
        )
        self.speech = SpeechService(backend: speechBackend ?? AVSpeechBackend())
    }

    // MARK: - Direct Swift API

    /// Preflight-only microphone permission state.
    public func permissionState() -> AudioPermissionState {
        permission.recordPermission()
    }

    /// Explicitly request microphone permission (only call from owner/UI paths).
    /// Blocks until the prompt resolves or `timeoutMs` elapses.
    public func requestMicrophonePermission(timeoutMs: Int) throws -> AudioPermissionRequestResult {
        let current = permission.recordPermission()
        if current != .undetermined {
            return AudioPermissionRequestResult(prompted: false, state: current)
        }
        let box = PermissionResultBox()
        let semaphore = DispatchSemaphore(value: 0)
        permission.requestRecordPermission { granted in
            box.set(granted)
            semaphore.signal()
        }
        let deadline = DispatchTime.now() + .milliseconds(timeoutMs)
        if semaphore.wait(timeout: deadline) == .timedOut {
            throw AudioError.timeout(
                "microphone permission request timed out after \(timeoutMs) ms"
            )
        }
        guard let granted = box.get() else {
            throw AudioError.timeout("microphone permission request returned no result")
        }
        var state = permission.recordPermission()
        if state == .undetermined {
            state = granted ? .granted : .denied
        }
        return AudioPermissionRequestResult(prompted: true, state: state)
    }

    public func speak(_ request: SpeechRequest) throws -> SpeechSpeakResult {
        if playback.isMuted {
            throw SpeechError.denied("audio output is muted")
        }
        return try speech.speak(request)
    }

    public func stopSpeech(
        reason: SpeechStopReason = .stop, boundary: SpeechBoundary = .immediate
    ) -> SpeechStopResult {
        speech.stop(reason: reason, boundary: boundary)
    }

    @discardableResult
    public func setMuted(_ muted: Bool) -> AudioMuteResult {
        let playbackResult = playback.setMuted(muted)
        var speechStopped = false
        var utteranceID: String?
        var audioEndID: String?
        var speechReason: SpeechStopReason?
        if muted {
            let stop = speech.stop(reason: .mute)
            speechStopped = stop.stopped
            utteranceID = stop.utteranceID
            audioEndID = stop.audioEndID
            speechReason = stop.reason
        }
        return AudioMuteResult(
            playback: playbackResult,
            speechStopped: speechStopped,
            speechUtteranceID: utteranceID,
            speechAudioEndID: audioEndID,
            speechReason: speechReason
        )
    }

    @discardableResult
    public func bargeIn() -> AudioBargeInResult {
        let playbackResult = playback.stop(reason: .bargeIn)
        let speechResult = speech.stop(reason: .bargeIn)
        return AudioBargeInResult(playback: playbackResult, speech: speechResult)
    }

    /// Stop all active audio and clear transient audio state (helper `reset`).
    public func reset() {
        speech.reset()
        playback.reset()
        capture.reset()
    }

    public func shutdown() {
        reset()
    }

    /// Dispatch one `audio.*` / `tts.*` op from `HelperSession`.
    public func handle(id: UInt64, op: String, fields: [String: Any]) -> Reply {
        do {
            switch op {
            case "audio.status":
                return handleStatus(id: id)
            case "audio.capture.start":
                return try handleCaptureStart(id: id, fields: fields)
            case "audio.capture.stop":
                return handleCaptureStop(id: id)
            case "audio.capture.cancel":
                return handleCaptureCancel(id: id)
            case "audio.capture.read":
                return try handleCaptureRead(id: id, fields: fields)
            case "audio.play":
                return try handlePlay(id: id, fields: fields)
            case "audio.stop":
                return try handleStop(id: id, fields: fields)
            case "audio.mute":
                return try handleMute(id: id, fields: fields)
            case "audio.barge_in":
                return handleBargeIn(id: id)
            case "audio.permission.request":
                return try handlePermissionRequest(id: id, fields: fields)
            case "tts.speak":
                return try handleTtsSpeak(id: id, fields: fields)
            case "tts.stop":
                return try handleTtsStop(id: id, fields: fields)
            case "tts.voices":
                return try handleTtsVoices(id: id, fields: fields)
            default:
                throw AudioError.unsupported("unknown audio op '\(HelperText.sanitize(op, limit: 64))'")
            }
        } catch let error as AudioError {
            return error.helperError().reply(id: id)
        } catch let error as SpeechError {
            return error.helperError().reply(id: id)
        } catch let error as HelperOpError {
            return error.reply(id: id)
        } catch {
            return HelperOpError.failed("audio operation failed").reply(id: id)
        }
    }

    // MARK: - Ops

    private func handleStatus(id: UInt64) -> Reply {
        let permission = permission.recordPermission()
        let captureSnapshot = capture.snapshot()
        let playbackSnapshot = playback.snapshot()
        let speechSnapshot = speech.snapshot()
        let payload: [String: Any] = [
            "source": "AVFoundation",
            "permissions": [
                "microphone": permission.rawValue,
                "granted": permission.isGranted
            ],
            "muted": playbackSnapshot.muted,
            "format": [
                "sample_rate": Int(AudioConstants.defaultSampleRateHz),
                "channels": AudioConstants.channels,
                "bits": AudioConstants.bitsPerSample,
                "frame_ms": Int(AudioConstants.defaultFrameMs),
                "frame_samples": AudioConstants.defaultFrameSamples
            ],
            "capture": Self.capturePayload(captureSnapshot),
            "playback": Self.playbackPayload(playbackSnapshot),
            "speech": Self.speechPayload(speechSnapshot)
        ]
        return Reply.success(id: id, payload: payload)
    }

    private func handleCaptureStart(id: UInt64, fields: [String: Any]) throws -> Reply {
        let rate = try AudioRequestParser.sampleRate(fields) ?? AudioConstants.defaultSampleRateHz
        let frameMs = try AudioRequestParser.optionalInt(
            fields, key: "frame_ms", range: 1...Int(AudioConstants.maxFrameMs),
            defaultValue: Int(AudioConstants.defaultFrameMs)
        )
        let maxQueueFrames = try AudioRequestParser.optionalInt(
            fields, key: "max_queue_frames",
            range: 1...AudioConstants.maxCaptureQueueFrames,
            defaultValue: AudioConstants.defaultCaptureQueueFrames
        )
        let config = AudioCaptureConfig(
            format: AudioFormat(sampleRateHz: rate),
            frameMs: UInt32(frameMs),
            maxQueueFrames: maxQueueFrames
        )
        let snapshot = try capture.start(config: config)
        var payload = Self.capturePayload(snapshot)
        payload["capture"] = true
        payload["permission"] = "granted"
        return Reply.success(id: id, payload: payload)
    }

    private func handleCaptureStop(id: UInt64) -> Reply {
        let result = capture.stop()
        var payload = Self.capturePayload(result.snapshot)
        payload["stopped"] = result.stopped
        payload["partial_samples_flushed"] = result.partialSamplesFlushed
        return Reply.success(id: id, payload: payload)
    }

    private func handleCaptureCancel(id: UInt64) -> Reply {
        let result = capture.cancel()
        var payload = Self.capturePayload(result.snapshot)
        payload["cancelled"] = result.cancelled
        payload["was_active"] = result.wasActive
        payload["discarded_frames"] = result.discardedFrames
        payload["discarded_samples"] = result.discardedSamples
        payload["discarded_bytes"] = result.discardedBytes
        payload["partial_samples_discarded"] = result.partialSamplesDiscarded
        return Reply.success(id: id, payload: payload)
    }

    private func handleCaptureRead(id: UInt64, fields: [String: Any]) throws -> Reply {
        let maxFrames = try AudioRequestParser.optionalInt(
            fields, key: "max_frames",
            range: 1...AudioConstants.maxCaptureQueueFrames, defaultValue: 32
        )
        let maxBytes = try AudioRequestParser.optionalInt(
            fields, key: "max_bytes",
            range: 2...AudioConstants.maxCaptureReadBytes, defaultValue: 65_536
        )
        let result = try capture.drain(maxFrames: maxFrames, maxBytes: maxBytes)
        let frames: [[String: Any]] = result.frames.map { frame in
            [
                "seq": Int(frame.seq),
                "timestamp_ms": Int(frame.timestampMs),
                "sample_rate": Int(frame.sampleRateHz),
                "samples": frame.samples.count,
                "bytes": frame.byteCount,
                "rms": frame.rmsNormalized,
                "pcm": frame.pcm16LE().base64EncodedString()
            ]
        }
        var payload = Self.capturePayload(result.snapshot)
        payload["frames"] = frames
        payload["frame_count"] = result.frameCount
        payload["sample_count"] = result.sampleCount
        payload["byte_count"] = result.byteCount
        payload["remaining_frames"] = result.remainingFrames
        payload["remaining_samples"] = result.remainingSamples
        payload["remaining_bytes"] = result.remainingBytes
        return Reply.success(id: id, payload: payload)
    }

    private func handlePlay(id: UInt64, fields: [String: Any]) throws -> Reply {
        let samples = try AudioRequestParser.pcm(fields)
        let rate = try AudioRequestParser.sampleRate(fields) ?? AudioConstants.defaultSampleRateHz
        let frameMs = try AudioRequestParser.optionalInt(
            fields, key: "frame_ms", range: 1...Int(AudioConstants.maxFrameMs),
            defaultValue: Int(AudioConstants.defaultFrameMs)
        )
        let result = try playback.play(
            samples: samples, sampleRateHz: rate, frameMs: UInt32(frameMs)
        )
        let payload: [String: Any] = [
            "queued": true,
            "play_id": result.playID,
            "audio_end_id": result.audioEndID,
            "frames": result.frames,
            "samples": result.samples,
            "bytes": result.bytes,
            "sample_rate": Int(result.sampleRateHz),
            "frame_ms": Int(result.frameMs),
            "duration_ms": Int(result.durationMs),
            "queued_frames": result.queuedFrames,
            "queued_samples": result.queuedSamples,
            "queued_bytes": result.queuedBytes,
            "state": result.state.rawValue
        ]
        return Reply.success(id: id, payload: payload)
    }

    private func handleStop(id: UInt64, fields: [String: Any]) throws -> Reply {
        var reason = try AudioRequestParser.playbackReason(fields)
        let bargeInFlag = try AudioRequestParser.optionalBool(fields, key: "barge_in") ?? false
        if bargeInFlag { reason = .bargeIn }
        let playbackResult = playback.stop(reason: reason)
        var speechStopped = false
        var speechUtteranceID: String?
        var speechAudioEndID: String?
        let stopSpeech = bargeInFlag || reason == .bargeIn
        if stopSpeech {
            let speechResult = speech.stop(reason: .bargeIn)
            speechStopped = speechResult.stopped
            speechUtteranceID = speechResult.utteranceID
            speechAudioEndID = speechResult.audioEndID
        }
        let payload: [String: Any] = [
            "stopped": playbackResult.stopped,
            "play_id": playbackResult.playID ?? NSNull(),
            "audio_end_id": playbackResult.audioEndID ?? NSNull(),
            "flushed_frames": playbackResult.flushedFrames,
            "flushed_samples": playbackResult.flushedSamples,
            "reason": playbackResult.reason.rawValue,
            "state": playbackResult.state.rawValue,
            "speech_stopped": speechStopped,
            "speech_utterance_id": speechUtteranceID ?? NSNull(),
            "speech_audio_end_id": speechAudioEndID ?? NSNull(),
            "speaking": speech.isSpeaking
        ]
        return Reply.success(id: id, payload: payload)
    }

    private func handleMute(id: UInt64, fields: [String: Any]) throws -> Reply {
        guard let raw = fields["muted"] else {
            throw AudioError.invalidArgs("muted is required and must be a boolean")
        }
        guard let muted = JSONSupport.bool(raw) else {
            throw AudioError.invalidArgs("muted is required and must be a boolean")
        }
        let result = setMuted(muted)
        let payload: [String: Any] = [
            "muted": result.playback.muted,
            "changed": result.playback.changed,
            "playback_stopped": result.playback.stopped,
            "play_id": result.playback.playID ?? NSNull(),
            "audio_end_id": result.playback.audioEndID ?? NSNull(),
            "flushed_frames": result.playback.flushedFrames,
            "flushed_samples": result.playback.flushedSamples,
            "speech_stopped": result.speechStopped,
            "speech_utterance_id": result.speechUtteranceID ?? NSNull(),
            "speech_audio_end_id": result.speechAudioEndID ?? NSNull(),
            "state": result.playback.state.rawValue,
            "speaking": speech.isSpeaking
        ]
        return Reply.success(id: id, payload: payload)
    }

    private func handleBargeIn(id: UInt64) -> Reply {
        let result = bargeIn()
        let payload: [String: Any] = [
            "barge_in": true,
            "stopped": result.playback.stopped,
            "play_id": result.playback.playID ?? NSNull(),
            "audio_end_id": result.playback.audioEndID ?? NSNull(),
            "flushed_frames": result.playback.flushedFrames,
            "flushed_samples": result.playback.flushedSamples,
            "state": result.playback.state.rawValue,
            "speech_stopped": result.speech.stopped,
            "speech_utterance_id": result.speech.utteranceID ?? NSNull(),
            "speech_audio_end_id": result.speech.audioEndID ?? NSNull(),
            "speech_reason": result.speech.reason.rawValue,
            "speaking": speech.isSpeaking
        ]
        return Reply.success(id: id, payload: payload)
    }

    private func handlePermissionRequest(id: UInt64, fields: [String: Any]) throws -> Reply {
        let timeoutMs = try AudioRequestParser.optionalInt(
            fields, key: "timeout_ms",
            range: AudioConstants.minPermissionTimeoutMs...AudioConstants.maxPermissionTimeoutMs,
            defaultValue: AudioConstants.defaultPermissionTimeoutMs
        )
        let result = try requestMicrophonePermission(timeoutMs: timeoutMs)
        let payload: [String: Any] = [
            "microphone": result.state.rawValue,
            "granted": result.state.isGranted,
            "prompted": result.prompted
        ]
        return Reply.success(id: id, payload: payload)
    }

    private func handleTtsSpeak(id: UInt64, fields: [String: Any]) throws -> Reply {
        guard let rawText = fields["text"] as? String else {
            throw SpeechError.invalidArgs("text is required and must be a string")
        }
        let voice = try AudioRequestParser.optionalTrimmedString(fields, key: "voice")
        let language = try AudioRequestParser.optionalTrimmedString(fields, key: "language")
        let rate = try AudioRequestParser.optionalDouble(
            fields, key: "rate", defaultValue: 1.0
        )
        let pitch = try AudioRequestParser.optionalDouble(
            fields, key: "pitch", defaultValue: 1.0
        )
        let volume = try AudioRequestParser.optionalDouble(
            fields, key: "volume", defaultValue: 1.0
        )
        let request = SpeechRequest(
            text: rawText,
            voice: voice,
            language: language,
            rateMultiplier: rate,
            pitch: pitch,
            volume: volume
        )
        let result = try speak(request)
        let payload: [String: Any] = [
            "speech_fallback": result.speechFallback,
            "utterance_id": result.utteranceID,
            "audio_end_id": result.audioEndID,
            "voice": result.voiceIdentifier ?? NSNull(),
            "language": result.language ?? NSNull(),
            "rate": Double(result.avRate),
            "rate_multiplier": result.rateMultiplier,
            "pitch": result.pitch,
            "volume": result.volume,
            "speaking": result.speaking,
            "replaced_utterance_id": result.replacedUtteranceID ?? NSNull(),
            "replaced_audio_end_id": result.replacedAudioEndID ?? NSNull()
        ]
        return Reply.success(id: id, payload: payload)
    }

    private func handleTtsStop(id: UInt64, fields: [String: Any]) throws -> Reply {
        let reason = try AudioRequestParser.speechStopReason(fields)
        let boundary = try AudioRequestParser.speechBoundary(fields)
        let result = stopSpeech(reason: reason, boundary: boundary)
        let payload: [String: Any] = [
            "stopped": result.stopped,
            "utterance_id": result.utteranceID ?? NSNull(),
            "audio_end_id": result.audioEndID ?? NSNull(),
            "reason": result.reason.rawValue,
            "boundary": result.boundary.rawValue,
            "speaking": result.speaking,
            "speech_fallback": true
        ]
        return Reply.success(id: id, payload: payload)
    }

    private func handleTtsVoices(id: UInt64, fields: [String: Any]) throws -> Reply {
        let language = try AudioRequestParser.optionalTrimmedString(fields, key: "language")
        if let language {
            let allowed = language.unicodeScalars.allSatisfy { scalar in
                let value = scalar.value
                let isAlphaNum = (value >= 48 && value <= 57)
                    || (value >= 65 && value <= 90) || (value >= 97 && value <= 122)
                return isAlphaNum || value == 45 || value == 95
            }
            guard allowed, language.unicodeScalars.count <= 35 else {
                throw AudioError.invalidArgs("language must be a language code like 'en-US'")
            }
        }
        let limit = try AudioRequestParser.optionalInt(
            fields, key: "limit", range: 1...200, defaultValue: 100
        )
        let all = speech.availableVoices()
        let filtered = SpeechVoiceResolver.filter(language: language, voices: all)
        let rows = filtered.prefix(limit).map { voice -> [String: Any] in
            [
                "id": voice.id,
                "name": voice.name,
                "language": voice.language,
                "quality": voice.quality
            ]
        }
        let payload: [String: Any] = [
            "voices": Array(rows),
            "count": rows.count,
            "total": filtered.count,
            "limit": limit
        ]
        return Reply.success(id: id, payload: payload)
    }

    // MARK: - Payload helpers

    static func capturePayload(_ snapshot: AudioCaptureSnapshot) -> [String: Any] {
        [
            "state": snapshot.state.rawValue,
            "active": snapshot.active,
            "sample_rate": Int(snapshot.sampleRateHz),
            "channels": AudioConstants.channels,
            "bits": AudioConstants.bitsPerSample,
            "frame_ms": Int(snapshot.frameMs),
            "frame_samples": snapshot.frameSamples,
            "max_queue_frames": snapshot.maxQueueFrames,
            "queued_frames": snapshot.queuedFrames,
            "queued_samples": snapshot.queuedSamples,
            "queued_bytes": snapshot.queuedBytes,
            "frames_captured": snapshot.framesCaptured,
            "frames_dropped": snapshot.framesDropped,
            "samples_captured": snapshot.samplesCaptured,
            "bytes_captured": snapshot.bytesCaptured,
            "device_changes": snapshot.deviceChanges,
            "interruptions": snapshot.interruptions,
            "last_error": snapshot.lastError ?? NSNull()
        ]
    }

    static func playbackPayload(_ snapshot: AudioPlaybackSnapshot) -> [String: Any] {
        [
            "state": snapshot.state.rawValue,
            "muted": snapshot.muted,
            "volume": Double(snapshot.volume),
            "sample_rate": Int(snapshot.sampleRateHz),
            "frame_ms": Int(snapshot.frameMs),
            "queued_frames": snapshot.queuedFrames,
            "queued_samples": snapshot.queuedSamples,
            "queued_bytes": snapshot.queuedBytes,
            "play_id": snapshot.playID ?? NSNull(),
            "audio_end_id": snapshot.audioEndID ?? NSNull(),
            "frames_played": snapshot.framesPlayed,
            "frames_cancelled": snapshot.framesCancelled,
            "plays_completed": snapshot.playsCompleted,
            "plays_cancelled": snapshot.playsCancelled,
            "last_end": playbackEndPayload(snapshot.lastEnd),
            "last_error": snapshot.lastError ?? NSNull()
        ]
    }

    private static func playbackEndPayload(_ end: AudioPlaybackEnd?) -> Any {
        guard let end else { return NSNull() }
        return [
            "play_id": end.playID,
            "audio_end_id": end.audioEndID,
            "reason": end.reason.rawValue,
            "cancelled": end.cancelled,
            "frames": end.frames,
            "samples": end.samples,
            "sample_rate": Int(end.sampleRateHz)
        ]
    }

    static func speechPayload(_ snapshot: SpeechSnapshot) -> [String: Any] {
        [
            "speaking": snapshot.speaking,
            "current_utterance_id": snapshot.currentUtteranceID ?? NSNull(),
            "current_voice_id": snapshot.currentVoiceID ?? NSNull(),
            "last_event": snapshot.lastEventKind?.rawValue ?? NSNull(),
            "last_event_utterance_id": snapshot.lastEventUtteranceID ?? NSNull(),
            "last_audio_end_id": snapshot.lastAudioEndID ?? NSNull(),
            "last_stop_reason": snapshot.lastStopReason?.rawValue ?? NSNull(),
            "last_error": snapshot.lastError ?? NSNull(),
            "completed": snapshot.completed,
            "cancelled": snapshot.cancelled,
            "failed": snapshot.failed,
            "voice_count": snapshot.voiceCount,
            "speech_fallback": true
        ]
    }
}

/// Strict request-field parsing for audio/TTS ops.
enum AudioRequestParser {
    static func sampleRate(_ fields: [String: Any]) throws -> UInt32? {
        var values: [UInt32] = []
        for key in ["sample_rate", "sample_rate_hz"] where fields[key] != nil {
            guard let raw = fields[key], let value = JSONSupport.uint32(raw) else {
                throw AudioError.invalidArgs("\(key) must be an integer")
            }
            guard AudioFormat.isSupportedRate(value) else {
                throw AudioError.invalidArgs(
                    "\(key) must be between \(AudioConstants.minSampleRateHz) and "
                        + "\(AudioConstants.maxSampleRateHz) Hz"
                )
            }
            values.append(value)
        }
        if let first = values.first {
            if values.contains(where: { $0 != first }) {
                throw AudioError.invalidArgs("conflicting sample_rate values")
            }
            return first
        }
        return nil
    }

    static func optionalInt(
        _ fields: [String: Any], key: String, range: ClosedRange<Int>, defaultValue: Int
    ) throws -> Int {
        guard let raw = fields[key] else { return defaultValue }
        guard let value = JSONSupport.int(raw), range.contains(value) else {
            throw AudioError.invalidArgs(
                "\(key) must be an integer between \(range.lowerBound) and \(range.upperBound)"
            )
        }
        return value
    }

    static func optionalBool(_ fields: [String: Any], key: String) throws -> Bool? {
        guard let raw = fields[key] else { return nil }
        guard let value = JSONSupport.bool(raw) else {
            throw AudioError.invalidArgs("\(key) must be a boolean")
        }
        return value
    }

    static func optionalString(_ fields: [String: Any], key: String) throws -> String? {
        guard let raw = fields[key] else { return nil }
        if raw is NSNull { return nil }
        guard let value = raw as? String else {
            throw AudioError.invalidArgs("\(key) must be a string")
        }
        return value
    }

    static func optionalTrimmedString(
        _ fields: [String: Any], key: String
    ) throws -> String? {
        guard let raw = fields[key] else { return nil }
        if raw is NSNull { return nil }
        guard let value = raw as? String else {
            throw AudioError.invalidArgs("\(key) must be a string")
        }
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            throw AudioError.invalidArgs("\(key) must be a non-empty string")
        }
        return trimmed
    }

    static func optionalDouble(
        _ fields: [String: Any], key: String, defaultValue: Double
    ) throws -> Double {
        guard let raw = fields[key] else { return defaultValue }
        guard let value = JSONSupport.double(raw) else {
            throw AudioError.invalidArgs("\(key) must be a number")
        }
        return value
    }

    static func pcm(_ fields: [String: Any]) throws -> [Int16] {
        guard let raw = fields["pcm"] ?? fields["pcm_base64"] else {
            throw AudioError.invalidArgs(
                "pcm is required (base64 PCM16, little-endian mono)"
            )
        }
        guard let text = raw as? String else {
            throw AudioError.invalidArgs("pcm must be a base64 string")
        }
        guard !text.isEmpty else {
            throw AudioError.invalidArgs("pcm is empty")
        }
        var padding = 0
        for scalar in text.unicodeScalars {
            let value = scalar.value
            if value == 61 { // '='
                padding += 1
                if padding > 2 {
                    throw AudioError.invalidArgs("pcm is not valid base64")
                }
                continue
            }
            let isAlphabet = (value >= 65 && value <= 90)
                || (value >= 97 && value <= 122)
                || (value >= 48 && value <= 57)
                || value == 43 || value == 47
            guard isAlphabet else {
                throw AudioError.invalidArgs("pcm is not valid base64")
            }
            guard padding == 0 else {
                throw AudioError.invalidArgs("pcm is not valid base64")
            }
        }
        guard padding == 0 || text.unicodeScalars.count % 4 == 0 else {
            throw AudioError.invalidArgs("pcm is not valid base64")
        }
        let maxEncoded = ((AudioConstants.maxPlayPcmBytes + 2) / 3) * 4
        guard text.utf8.count <= maxEncoded else {
            throw AudioError.invalidArgs(
                "pcm payload exceeds \(AudioConstants.maxPlayPcmBytes) bytes"
            )
        }
        guard let data = Data(base64Encoded: text, options: []) else {
            throw AudioError.invalidArgs("pcm is not valid base64")
        }
        guard !data.isEmpty else {
            throw AudioError.invalidArgs("pcm is empty")
        }
        guard data.count % 2 == 0 else {
            throw AudioError.invalidArgs("pcm16 payload must have an even byte length")
        }
        guard data.count <= AudioConstants.maxPlayPcmBytes else {
            throw AudioError.invalidArgs(
                "pcm payload has \(data.count) bytes, max is \(AudioConstants.maxPlayPcmBytes)"
            )
        }
        return PCMConversion.samplesFromPCM16LE(data)
    }

    static func playbackReason(_ fields: [String: Any]) throws -> AudioPlaybackEndReason {
        guard let raw = try optionalString(fields, key: "reason") else { return .stopped }
        let normalized = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            .lowercased().replacingOccurrences(of: "-", with: "_")
        switch normalized {
        case "stop", "stopped": return .stopped
        case "barge_in", "bargein", "interrupt": return .bargeIn
        default:
            throw AudioError.invalidArgs("reason must be 'stop', 'interrupt' or 'barge_in'")
        }
    }

    static func speechStopReason(_ fields: [String: Any]) throws -> SpeechStopReason {
        guard let raw = try optionalString(fields, key: "reason") else { return .stop }
        let normalized = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            .lowercased().replacingOccurrences(of: "-", with: "_")
        switch normalized {
        case "stop", "stopped": return .stop
        case "interrupt", "interrupted": return .interrupt
        case "barge_in", "bargein": return .bargeIn
        case "mute", "muted": return .mute
        default:
            throw AudioError.invalidArgs(
                "reason must be 'stop', 'interrupt', 'barge_in' or 'mute'"
            )
        }
    }

    static func speechBoundary(_ fields: [String: Any]) throws -> SpeechBoundary {
        guard let raw = try optionalString(fields, key: "boundary") else { return .immediate }
        let normalized = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        switch normalized {
        case "immediate": return .immediate
        case "word": return .word
        default:
            throw AudioError.invalidArgs("boundary must be 'immediate' or 'word'")
        }
    }
}
