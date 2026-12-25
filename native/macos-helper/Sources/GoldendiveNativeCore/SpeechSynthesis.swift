import Foundation

/// Voice catalog entry mapped from `AVSpeechSynthesisVoice.speechVoices()`.
public struct SpeechVoice: Equatable, Sendable {
    public let id: String
    public let name: String
    public let language: String
    public let quality: String

    public init(id: String, name: String, language: String, quality: String) {
        self.id = id
        self.name = name
        self.language = language
        self.quality = quality
    }
}

public enum SpeechStopReason: String, Equatable, Sendable {
    case stop
    case interrupt
    case bargeIn = "barge_in"
    case mute
    case reset
}

public enum SpeechBoundary: String, Equatable, Sendable {
    case immediate
    case word
}

/// Normalized speech request from helper/API callers.
public struct SpeechRequest: Equatable, Sendable {
    public let text: String
    public let voice: String?
    public let language: String?
    /// Multiplier over the system default rate (`1.0` = default, range `0.25...2.0`).
    public let rateMultiplier: Double
    /// `AVSpeechUtterance.pitchMultiplier` range (`0.5...2.0`, default `1.0`).
    public let pitch: Double
    /// Output volume (`0...1`, default `1.0`).
    public let volume: Double

    public init(
        text: String,
        voice: String? = nil,
        language: String? = nil,
        rateMultiplier: Double = 1.0,
        pitch: Double = 1.0,
        volume: Double = 1.0
    ) {
        self.text = text
        self.voice = voice
        self.language = language
        self.rateMultiplier = rateMultiplier
        self.pitch = pitch
        self.volume = volume
    }
}

/// Utterance passed to a speech backend. `rate` is already in AVSpeech units.
public struct SpeechUtteranceSpec: Equatable, Sendable {
    public let utteranceID: String
    public let text: String
    public let voiceIdentifier: String?
    public let language: String?
    public let rate: Float
    public let pitch: Float
    public let volume: Float
}

public enum SpeechEventKind: String, Equatable, Sendable {
    case started
    case finished
    case cancelled
    case error
}

public struct SpeechEvent: Equatable, Sendable {
    public let kind: SpeechEventKind
    public let utteranceID: String
    public let message: String?

    public init(kind: SpeechEventKind, utteranceID: String, message: String? = nil) {
        self.kind = kind
        self.utteranceID = utteranceID
        self.message = message
    }
}

/// Speech backend contract (real: `AVSpeechSynthesizer`; fake in tests).
/// Delegates/callbacks report utterance lifecycle via `onEvent`.
public protocol SpeechSynthesizerBackend: AnyObject {
    var onEvent: ((SpeechEvent) -> Void)? { get set }
    var isSpeaking: Bool { get }
    var availableVoices: [SpeechVoice] { get }
    func speak(_ spec: SpeechUtteranceSpec) throws
    func stop(boundary: SpeechBoundary) -> Bool
}

public enum SpeechError: Error, Equatable, Sendable {
    case emptyText
    case tooLong(chars: Int, max: Int)
    case invalidArgs(String)
    case unsupported(String)
    case denied(String)
    case failed(String)

    public func helperError() -> HelperOpError {
        switch self {
        case .emptyText:
            return .invalidArgs("tts text is empty")
        case .tooLong(let chars, let max):
            return .invalidArgs("tts text has \(chars) chars, max is \(max)")
        case .invalidArgs(let message):
            return .invalidArgs(message)
        case .unsupported(let message):
            return .unsupported(message)
        case .denied(let message):
            return .denied(message)
        case .failed(let message):
            return .failed(message)
        }
    }
}

/// Pure mapping from rate multipliers to AVSpeech utterance rates. The
/// constants mirror `AVSpeechUtteranceMinimumSpeechRate` (0.0),
/// `AVSpeechUtteranceDefaultSpeechRate` (0.5) and
/// `AVSpeechUtteranceMaximumSpeechRate` (1.0).
public enum SpeechRateMapping {
    public static let minAVRate: Float = 0.0
    public static let defaultAVRate: Float = 0.5
    public static let maxAVRate: Float = 1.0
    public static let minMultiplier: Double = 0.25
    public static let maxMultiplier: Double = 2.0
    public static let minPitch: Double = 0.5
    public static let maxPitch: Double = 2.0

    public static func avRate(multiplier: Double) -> Float {
        let value = Float(Double(defaultAVRate) * multiplier)
        guard value.isFinite else { return defaultAVRate }
        return max(minAVRate, min(maxAVRate, value))
    }
}

/// Deterministic voice selection: identifier → name → language exact → language prefix.
public enum SpeechVoiceResolver {
    public static func resolve(query: String, in voices: [SpeechVoice]) -> SpeechVoice? {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        if let exact = voices.first(where: { $0.id == trimmed }) { return exact }
        let lower = trimmed.lowercased()
        if let byID = voices.first(where: { $0.id.lowercased() == lower }) { return byID }
        if let byName = voices.first(where: { $0.name.lowercased() == lower }) { return byName }
        if let byLanguage = voices.first(where: { $0.language.lowercased() == lower }) {
            return byLanguage
        }
        return voices.first {
            let language = $0.language.lowercased()
            return language.hasPrefix(lower + "-") || language.hasPrefix(lower + "_")
        }
    }

    public static func filter(language: String?, voices: [SpeechVoice]) -> [SpeechVoice] {
        guard let raw = language else { return voices }
        let query = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !query.isEmpty else { return voices }
        return voices.filter {
            let candidate = $0.language.lowercased()
            return candidate == query
                || candidate.hasPrefix(query + "-")
                || candidate.hasPrefix(query + "_")
        }
    }
}

public struct SpeechSpeakResult: Equatable, Sendable {
    public let utteranceID: String
    public let audioEndID: String
    public let voiceIdentifier: String?
    public let language: String?
    public let rateMultiplier: Double
    public let avRate: Float
    public let pitch: Double
    public let volume: Double
    public let speaking: Bool
    public let speechFallback: Bool
    public let replacedUtteranceID: String?
    public let replacedAudioEndID: String?
}

public struct SpeechStopResult: Equatable, Sendable {
    public let stopped: Bool
    public let utteranceID: String?
    public let audioEndID: String?
    public let reason: SpeechStopReason
    public let boundary: SpeechBoundary
    public let speaking: Bool
}

public struct SpeechSnapshot: Equatable, Sendable {
    public let speaking: Bool
    public let currentUtteranceID: String?
    public let currentVoiceID: String?
    public let lastEventKind: SpeechEventKind?
    public let lastEventUtteranceID: String?
    public let lastAudioEndID: String?
    public let lastStopReason: SpeechStopReason?
    public let lastError: String?
    public let completed: Int
    public let cancelled: Int
    public let failed: Int
    public let voiceCount: Int
}

/// Thread-safe system TTS state machine. It validates text/voice/rate/pitch,
/// emits `speech_fallback = true` results with `audio_end_id`, tracks
/// started/finished/cancelled/error callbacks, and supports synchronous
/// stop/interrupt/barge-in cancellation. It never logs or echoes spoken text.
public final class SpeechService: @unchecked Sendable {
    private struct ActiveUtterance {
        let id: String
        let audioEndID: String
        let voiceIdentifier: String?
        let language: String?
    }

    private let lock = NSRecursiveLock()
    private let backend: SpeechSynthesizerBackend
    private let maxChars: Int

    private var current: ActiveUtterance?
    private var nextIndex: UInt64 = 0
    private var lastEvent: SpeechEvent?
    private var lastAudioEndID: String?
    private var lastStopReason: SpeechStopReason?
    private var lastError: String?
    private var completed = 0
    private var cancelled = 0
    private var failed = 0

    /// Utterance lifecycle observer (started/finished/cancelled/error).
    public var onEvent: ((SpeechEvent) -> Void)?

    public init(
        backend: SpeechSynthesizerBackend? = nil,
        maxChars: Int = AudioConstants.maxTtsChars
    ) {
        let resolvedBackend = backend ?? AVSpeechBackend()
        self.backend = resolvedBackend
        self.maxChars = maxChars
        resolvedBackend.onEvent = { [weak self] event in
            self?.handleEvent(event)
        }
    }

    public var isSpeaking: Bool {
        lock.lock()
        defer { lock.unlock() }
        return current != nil
    }

    public func availableVoices() -> [SpeechVoice] {
        backend.availableVoices.sorted {
            if $0.language != $1.language { return $0.language < $1.language }
            if $0.name != $1.name { return $0.name < $1.name }
            return $0.id < $1.id
        }
    }

    public func speak(_ request: SpeechRequest) throws -> SpeechSpeakResult {
        lock.lock()
        defer { lock.unlock() }
        let trimmedText = request.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedText.isEmpty else { throw SpeechError.emptyText }
        let chars = request.text.unicodeScalars.count
        guard chars <= maxChars else { throw SpeechError.tooLong(chars: chars, max: maxChars) }
        guard request.rateMultiplier.isFinite,
              request.rateMultiplier >= SpeechRateMapping.minMultiplier,
              request.rateMultiplier <= SpeechRateMapping.maxMultiplier else {
            throw SpeechError.invalidArgs(
                "rate must be between \(SpeechRateMapping.minMultiplier) and "
                    + "\(SpeechRateMapping.maxMultiplier)"
            )
        }
        guard request.pitch.isFinite,
              request.pitch >= SpeechRateMapping.minPitch,
              request.pitch <= SpeechRateMapping.maxPitch else {
            throw SpeechError.invalidArgs(
                "pitch must be between \(SpeechRateMapping.minPitch) and "
                    + "\(SpeechRateMapping.maxPitch)"
            )
        }
        guard request.volume.isFinite, request.volume >= 0, request.volume <= 1 else {
            throw SpeechError.invalidArgs("volume must be between 0 and 1")
        }
        let trimmedVoice: String?
        if let rawVoice = request.voice {
            let trimmed = rawVoice.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else {
                throw SpeechError.invalidArgs("voice must be a non-empty string")
            }
            guard trimmed.unicodeScalars.count <= AudioConstants.maxVoiceQueryChars else {
                throw SpeechError.invalidArgs(
                    "voice query is too long (max \(AudioConstants.maxVoiceQueryChars) chars)"
                )
            }
            trimmedVoice = trimmed
        } else {
            trimmedVoice = nil
        }
        let normalizedLanguage: String?
        if let rawLanguage = request.language {
            let trimmed = rawLanguage.trimmingCharacters(in: .whitespacesAndNewlines)
            guard Self.isValidLanguageCode(trimmed) else {
                throw SpeechError.invalidArgs("language must be a language code like 'en-US'")
            }
            normalizedLanguage = trimmed
        } else {
            normalizedLanguage = nil
        }

        let voices = backend.availableVoices
        var voiceIdentifier: String?
        var resolvedLanguage: String?
        if let query = trimmedVoice {
            guard let voice = SpeechVoiceResolver.resolve(query: query, in: voices) else {
                throw SpeechError.unsupported(
                    "voice not available: \(HelperText.sanitize(query, limit: AudioConstants.maxVoiceQueryChars))"
                )
            }
            voiceIdentifier = voice.id
            resolvedLanguage = voice.language
        } else if let language = normalizedLanguage {
            guard let voice = SpeechVoiceResolver.resolve(query: language, in: voices) else {
                throw SpeechError.unsupported(
                    "language not available: \(HelperText.sanitize(language, limit: 35))"
                )
            }
            voiceIdentifier = voice.id
            resolvedLanguage = voice.language
        }

        var replacedUtteranceID: String?
        var replacedAudioEndID: String?
        if current != nil {
            let previous = stopLocked(reason: .interrupt, boundary: .immediate)
            replacedUtteranceID = previous.utteranceID
            replacedAudioEndID = previous.audioEndID
        }

        let index = nextIndex
        nextIndex &+= 1
        let utteranceID = "speech-\(index)"
        let audioEndID = "system-\(index)"
        let avRate = SpeechRateMapping.avRate(multiplier: request.rateMultiplier)
        let spec = SpeechUtteranceSpec(
            utteranceID: utteranceID,
            text: request.text,
            voiceIdentifier: voiceIdentifier,
            language: resolvedLanguage,
            rate: avRate,
            pitch: Float(request.pitch),
            volume: Float(request.volume)
        )
        current = ActiveUtterance(
            id: utteranceID,
            audioEndID: audioEndID,
            voiceIdentifier: voiceIdentifier,
            language: resolvedLanguage
        )
        lastEvent = nil
        do {
            try backend.speak(spec)
        } catch {
            if current?.id == utteranceID { current = nil }
            let mapped: SpeechError
            if let speech = error as? SpeechError {
                mapped = speech
            } else {
                mapped = .failed("speech synthesis failed")
            }
            failed += 1
            lastError = mapped.helperError().message
            let event = SpeechEvent(kind: .error, utteranceID: utteranceID, message: lastError)
            lastEvent = event
            onEvent?(event)
            throw mapped
        }
        let speaking = current?.id == utteranceID
        return SpeechSpeakResult(
            utteranceID: utteranceID,
            audioEndID: audioEndID,
            voiceIdentifier: voiceIdentifier,
            language: resolvedLanguage,
            rateMultiplier: request.rateMultiplier,
            avRate: avRate,
            pitch: request.pitch,
            volume: request.volume,
            speaking: speaking,
            speechFallback: true,
            replacedUtteranceID: replacedUtteranceID,
            replacedAudioEndID: replacedAudioEndID
        )
    }

    @discardableResult
    public func stop(
        reason: SpeechStopReason = .stop, boundary: SpeechBoundary = .immediate
    ) -> SpeechStopResult {
        lock.lock()
        defer { lock.unlock() }
        return stopLocked(reason: reason, boundary: boundary)
    }

    /// Stop any active speech and clear transient state/counters (helper `reset`).
    /// Utterance IDs remain monotonic across resets.
    public func reset() {
        lock.lock()
        defer { lock.unlock() }
        if current != nil {
            _ = backend.stop(boundary: .immediate)
            current = nil
        }
        lastEvent = nil
        lastAudioEndID = nil
        lastStopReason = nil
        lastError = nil
        completed = 0
        cancelled = 0
        failed = 0
    }

    public func snapshot() -> SpeechSnapshot {
        lock.lock()
        defer { lock.unlock() }
        return SpeechSnapshot(
            speaking: current != nil,
            currentUtteranceID: current?.id,
            currentVoiceID: current?.voiceIdentifier,
            lastEventKind: lastEvent?.kind,
            lastEventUtteranceID: lastEvent?.utteranceID,
            lastAudioEndID: lastAudioEndID,
            lastStopReason: lastStopReason,
            lastError: lastError,
            completed: completed,
            cancelled: cancelled,
            failed: failed,
            voiceCount: backend.availableVoices.count
        )
    }

    /// Test/direct-Swift hook: inject a backend utterance event.
    public func handleEvent(_ event: SpeechEvent) {
        lock.lock()
        defer { lock.unlock() }
        switch event.kind {
        case .started:
            guard let active = current, active.id == event.utteranceID else { return }
            lastEvent = event
            onEvent?(event)
        case .finished:
            guard let active = current, active.id == event.utteranceID else { return }
            current = nil
            completed += 1
            lastEvent = event
            lastAudioEndID = active.audioEndID
            onEvent?(event)
        case .cancelled:
            guard let active = current, active.id == event.utteranceID else { return }
            current = nil
            cancelled += 1
            lastEvent = event
            lastAudioEndID = active.audioEndID
            onEvent?(event)
        case .error:
            guard let active = current, active.id == event.utteranceID else { return }
            current = nil
            failed += 1
            let sanitized = HelperText.sanitize(
                event.message ?? "speech synthesis failed", limit: 160
            )
            lastError = sanitized
            lastAudioEndID = active.audioEndID
            let sanitizedEvent = SpeechEvent(
                kind: .error, utteranceID: event.utteranceID, message: sanitized
            )
            lastEvent = sanitizedEvent
            onEvent?(sanitizedEvent)
        }
    }

    // MARK: - private

    private func stopLocked(
        reason: SpeechStopReason, boundary: SpeechBoundary
    ) -> SpeechStopResult {
        guard let active = current else {
            return SpeechStopResult(
                stopped: false, utteranceID: nil, audioEndID: nil,
                reason: reason, boundary: boundary, speaking: false
            )
        }
        _ = backend.stop(boundary: boundary)
        current = nil
        cancelled += 1
        lastAudioEndID = active.audioEndID
        lastStopReason = reason
        let event = SpeechEvent(kind: .cancelled, utteranceID: active.id, message: reason.rawValue)
        lastEvent = event
        onEvent?(event)
        return SpeechStopResult(
            stopped: true, utteranceID: active.id, audioEndID: active.audioEndID,
            reason: reason, boundary: boundary, speaking: false
        )
    }

    private static func isValidLanguageCode(_ code: String) -> Bool {
        let scalars = Array(code.unicodeScalars)
        guard scalars.count >= 2, scalars.count <= 35 else { return false }
        for scalar in scalars {
            let value = scalar.value
            let isDigit = value >= 48 && value <= 57
            let isUpper = value >= 65 && value <= 90
            let isLower = value >= 97 && value <= 122
            let isSeparator = value == 45 || value == 95 // - or _
            guard isDigit || isUpper || isLower || isSeparator else { return false }
        }
        return true
    }
}
