import XCTest
@testable import GoldendiveNativeCore

final class SpeechServiceTests: XCTestCase {
    func testVoiceResolutionAndFiltering() {
        let voices = FakeSpeechBackend.defaultVoices
        XCTAssertEqual(
            SpeechVoiceResolver.resolve(query: "com.apple.voice.compact.en-US.Samantha", in: voices)?.name,
            "Samantha"
        )
        XCTAssertEqual(SpeechVoiceResolver.resolve(query: "samantha", in: voices)?.name, "Samantha")
        XCTAssertEqual(SpeechVoiceResolver.resolve(query: "en-US", in: voices)?.name, "Samantha")
        XCTAssertEqual(SpeechVoiceResolver.resolve(query: "zh", in: voices)?.name, "Tingting")
        XCTAssertEqual(SpeechVoiceResolver.resolve(query: "en", in: voices)?.name, "Samantha")
        XCTAssertNil(SpeechVoiceResolver.resolve(query: "klingon", in: voices))
        XCTAssertNil(SpeechVoiceResolver.resolve(query: "   ", in: voices))

        XCTAssertEqual(
            SpeechVoiceResolver.filter(language: "en", voices: voices).map(\.name),
            ["Samantha", "Daniel"]
        )
        XCTAssertEqual(
            SpeechVoiceResolver.filter(language: "ZH-cn", voices: voices).map(\.name),
            ["Tingting"]
        )
        XCTAssertEqual(
            SpeechVoiceResolver.filter(language: nil, voices: voices).count, voices.count
        )
    }

    func testRateMappingAndRequestValidation() {
        XCTAssertEqual(SpeechRateMapping.avRate(multiplier: 1.0), 0.5, accuracy: 0.0001)
        XCTAssertEqual(SpeechRateMapping.avRate(multiplier: 2.0), 1.0, accuracy: 0.0001)
        XCTAssertEqual(SpeechRateMapping.avRate(multiplier: 0.25), 0.125, accuracy: 0.0001)
        XCTAssertEqual(SpeechRateMapping.avRate(multiplier: 10.0), 1.0, accuracy: 0.0001)

        let harness = makeAudioHarness()
        let speech = harness.service.speech
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "   "))) { error in
            XCTAssertEqual(error as? SpeechError, .emptyText)
        }
        let tooLong = String(repeating: "a", count: AudioConstants.maxTtsChars + 1)
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: tooLong))) { error in
            XCTAssertEqual(error as? SpeechError, .tooLong(chars: 2_001, max: 2_000))
        }
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hi", rateMultiplier: 0.1))) { error in
            guard let speechError = error as? SpeechError,
                  case .invalidArgs(let message) = speechError else {
                return XCTFail("expected invalidArgs, got \(error)")
            }
            XCTAssertTrue(message.contains("rate"))
        }
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hi", pitch: 2.5)))
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hi", volume: -0.1)))
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hi", volume: 1.1)))
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hi", voice: "   ")))
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hi", language: "en US!")))
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hi", rateMultiplier: .nan)))
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hi", pitch: .infinity)))
        XCTAssertTrue(harness.speechBackend.speakCalls.isEmpty)
        XCTAssertFalse(speech.isSpeaking)

        // 2000 chars (the limit) is accepted.
        let maxText = String(repeating: "b", count: AudioConstants.maxTtsChars)
        XCTAssertNoThrow(try speech.speak(SpeechRequest(text: maxText)))
    }

    func testSpeakResolvesVoiceAndEmitsSpeechFallbackResult() throws {
        let harness = makeAudioHarness()
        let speech = harness.service.speech
        let result = try speech.speak(SpeechRequest(
            text: "hello world", voice: "Samantha", rateMultiplier: 1.5,
            pitch: 1.25, volume: 0.75
        ))
        XCTAssertEqual(result.utteranceID, "speech-0")
        XCTAssertEqual(result.audioEndID, "system-0")
        XCTAssertEqual(result.voiceIdentifier, "com.apple.voice.compact.en-US.Samantha")
        XCTAssertEqual(result.language, "en-US")
        XCTAssertEqual(result.rateMultiplier, 1.5)
        XCTAssertEqual(result.avRate, 0.75, accuracy: 0.0001)
        XCTAssertEqual(result.pitch, 1.25)
        XCTAssertEqual(result.volume, 0.75)
        XCTAssertTrue(result.speaking)
        XCTAssertTrue(result.speechFallback)
        XCTAssertNil(result.replacedUtteranceID)
        XCTAssertNil(result.replacedAudioEndID)

        let spec = harness.speechBackend.speakCalls[0]
        XCTAssertEqual(spec.utteranceID, "speech-0")
        XCTAssertEqual(spec.text, "hello world")
        XCTAssertEqual(spec.voiceIdentifier, "com.apple.voice.compact.en-US.Samantha")
        XCTAssertEqual(spec.language, "en-US")
        XCTAssertEqual(spec.rate, 0.75, accuracy: 0.0001)
        XCTAssertEqual(spec.pitch, 1.25)
        XCTAssertEqual(spec.volume, 0.75)

        // Language-only selection resolves the first matching voice.
        let byLanguage = try speech.speak(SpeechRequest(
            text: "你好", language: "zh-CN"
        ))
        XCTAssertEqual(byLanguage.utteranceID, "speech-1")
        XCTAssertEqual(byLanguage.audioEndID, "system-1")
        XCTAssertEqual(byLanguage.voiceIdentifier, "com.apple.voice.compact.zh-CN.Tingting")
        XCTAssertEqual(byLanguage.language, "zh-CN")
        XCTAssertEqual(byLanguage.replacedUtteranceID, "speech-0")
        XCTAssertEqual(byLanguage.replacedAudioEndID, "system-0")

        // No voice/language uses the backend default.
        let defaultVoice = try speech.speak(SpeechRequest(text: "plain"))
        XCTAssertNil(defaultVoice.voiceIdentifier)
        XCTAssertNil(defaultVoice.language)
        let defaultSpec = harness.speechBackend.speakCalls.last
        XCTAssertNil(defaultSpec?.voiceIdentifier)
        XCTAssertNil(defaultSpec?.language)
    }

    func testEventsUpdateStateAndIgnoreStaleUtterances() throws {
        let harness = makeAudioHarness()
        let speech = harness.service.speech
        var events: [SpeechEvent] = []
        speech.onEvent = { events.append($0) }
        let result = try speech.speak(SpeechRequest(text: "hello"))
        XCTAssertTrue(speech.isSpeaking)

        speech.handleEvent(SpeechEvent(kind: .started, utteranceID: result.utteranceID))
        XCTAssertEqual(speech.snapshot().lastEventKind, .started)
        XCTAssertEqual(speech.snapshot().lastEventUtteranceID, result.utteranceID)
        XCTAssertEqual(events.map(\.kind), [.started])

        speech.handleEvent(SpeechEvent(kind: .finished, utteranceID: "speech-999"))
        XCTAssertTrue(speech.isSpeaking)
        XCTAssertEqual(events.count, 1)

        speech.handleEvent(SpeechEvent(kind: .finished, utteranceID: result.utteranceID))
        let snapshot = speech.snapshot()
        XCTAssertFalse(snapshot.speaking)
        XCTAssertNil(snapshot.currentUtteranceID)
        XCTAssertEqual(snapshot.completed, 1)
        XCTAssertEqual(snapshot.cancelled, 0)
        XCTAssertEqual(snapshot.failed, 0)
        XCTAssertEqual(snapshot.lastEventKind, .finished)
        XCTAssertEqual(snapshot.lastAudioEndID, result.audioEndID)
        XCTAssertEqual(events.map(\.kind), [.started, .finished])

        // Late events for finished utterances are ignored.
        speech.handleEvent(SpeechEvent(kind: .cancelled, utteranceID: result.utteranceID))
        XCTAssertEqual(speech.snapshot().cancelled, 0)
        XCTAssertEqual(events.count, 2)
    }

    func testReplacingSpeechInterruptsPreviousUtterance() throws {
        let harness = makeAudioHarness()
        let speech = harness.service.speech
        var events: [SpeechEvent] = []
        speech.onEvent = { events.append($0) }
        let first = try speech.speak(SpeechRequest(text: "first"))
        let second = try speech.speak(SpeechRequest(text: "second"))
        XCTAssertEqual(second.replacedUtteranceID, first.utteranceID)
        XCTAssertEqual(second.replacedAudioEndID, first.audioEndID)
        XCTAssertEqual(harness.speechBackend.stopCalls, [.immediate])
        XCTAssertEqual(events.count, 1)
        XCTAssertEqual(events[0].kind, .cancelled)
        XCTAssertEqual(events[0].utteranceID, first.utteranceID)
        XCTAssertEqual(events[0].message, "interrupt")

        let snapshot = speech.snapshot()
        XCTAssertTrue(snapshot.speaking)
        XCTAssertEqual(snapshot.currentUtteranceID, second.utteranceID)
        XCTAssertEqual(snapshot.cancelled, 1)
        XCTAssertEqual(snapshot.lastAudioEndID, first.audioEndID)

        // Stale didCancel from the backend for the replaced utterance is ignored.
        speech.handleEvent(SpeechEvent(kind: .cancelled, utteranceID: first.utteranceID))
        XCTAssertEqual(speech.snapshot().cancelled, 1)
        XCTAssertTrue(speech.isSpeaking)

        speech.handleEvent(SpeechEvent(kind: .finished, utteranceID: second.utteranceID))
        XCTAssertFalse(speech.isSpeaking)
        XCTAssertEqual(speech.snapshot().completed, 1)
    }

    func testStopImmediateWordAndBargeIn() throws {
        let harness = makeAudioHarness()
        let speech = harness.service.speech
        var events: [SpeechEvent] = []
        speech.onEvent = { events.append($0) }
        XCTAssertFalse(speech.stop().stopped)
        XCTAssertTrue(harness.speechBackend.stopCalls.isEmpty)

        let result = try speech.speak(SpeechRequest(text: "long speech"))
        let stopped = speech.stop(reason: .bargeIn, boundary: .word)
        XCTAssertTrue(stopped.stopped)
        XCTAssertEqual(stopped.utteranceID, result.utteranceID)
        XCTAssertEqual(stopped.audioEndID, result.audioEndID)
        XCTAssertEqual(stopped.reason, .bargeIn)
        XCTAssertEqual(stopped.boundary, .word)
        XCTAssertFalse(stopped.speaking)
        XCTAssertEqual(harness.speechBackend.stopCalls, [.word])
        XCTAssertEqual(events.map(\.kind), [.cancelled])
        XCTAssertEqual(events[0].message, "barge_in")
        let snapshot = speech.snapshot()
        XCTAssertFalse(snapshot.speaking)
        XCTAssertEqual(snapshot.cancelled, 1)
        XCTAssertEqual(snapshot.lastStopReason, .bargeIn)
        XCTAssertEqual(snapshot.lastAudioEndID, result.audioEndID)

        let again = speech.stop()
        XCTAssertFalse(again.stopped)
        XCTAssertEqual(harness.speechBackend.stopCalls, [.word])
        XCTAssertEqual(events.count, 1)
    }

    func testUnsupportedVoiceBackendErrorsAndErrorEvents() throws {
        let harness = makeAudioHarness()
        let speech = harness.service.speech
        var events: [SpeechEvent] = []
        speech.onEvent = { events.append($0) }

        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "secret text", voice: "NoSuchVoice"))) { error in
            guard let speechError = error as? SpeechError,
                  case .unsupported(let message) = speechError else {
                return XCTFail("expected unsupported, got \(error)")
            }
            XCTAssertTrue(message.contains("voice not available"))
            XCTAssertFalse(message.contains("secret text"))
        }
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "secret text", language: "fr-FR"))) { error in
            guard let speechError = error as? SpeechError,
                  case .unsupported(let message) = speechError else {
                return XCTFail("expected unsupported, got \(error)")
            }
            XCTAssertTrue(message.contains("language not available"))
            XCTAssertFalse(message.contains("secret text"))
        }
        XCTAssertTrue(harness.speechBackend.speakCalls.isEmpty)

        harness.speechBackend.speakError = SpeechError.unsupported("voice is not available")
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hello"))) { error in
            XCTAssertEqual(error as? SpeechError, .unsupported("voice is not available"))
        }
        XCTAssertFalse(speech.isSpeaking)
        XCTAssertEqual(speech.snapshot().failed, 1)
        XCTAssertEqual(speech.snapshot().lastEventKind, .error)
        XCTAssertEqual(events.map(\.kind), [.error])

        harness.speechBackend.speakError = NSError(domain: "test", code: 1)
        XCTAssertThrowsError(try speech.speak(SpeechRequest(text: "hello"))) { error in
            XCTAssertEqual(error as? SpeechError, .failed("speech synthesis failed"))
        }

        // Backend error event after a successful start updates state and sanitizes.
        harness.speechBackend.speakError = nil
        let result = try speech.speak(SpeechRequest(text: "hello"))
        XCTAssertTrue(speech.isSpeaking)
        speech.handleEvent(SpeechEvent(
            kind: .error, utteranceID: result.utteranceID,
            message: "decoder\nfailed\tbadly"
        ))
        let snapshot = speech.snapshot()
        XCTAssertFalse(snapshot.speaking)
        XCTAssertEqual(snapshot.failed, 3)
        XCTAssertEqual(snapshot.lastError, "decoder failed badly")
        XCTAssertEqual(snapshot.lastEventKind, .error)
        XCTAssertEqual(snapshot.lastAudioEndID, result.audioEndID)
    }

    func testSynchronousFinishDuringSpeakIsHandled() throws {
        let harness = makeAudioHarness()
        let speech = harness.service.speech
        harness.speechBackend.autoFinishOnSpeak = true
        let result = try speech.speak(SpeechRequest(text: "instant"))
        XCTAssertFalse(result.speaking)
        XCTAssertFalse(speech.isSpeaking)
        let snapshot = speech.snapshot()
        XCTAssertEqual(snapshot.completed, 1)
        XCTAssertEqual(snapshot.lastEventKind, .finished)
        XCTAssertEqual(snapshot.lastAudioEndID, result.audioEndID)
    }

    func testResetStopsSpeechAndRetainsMonotonicIDs() throws {
        let harness = makeAudioHarness()
        let speech = harness.service.speech
        _ = try speech.speak(SpeechRequest(text: "one"))
        speech.reset()
        XCTAssertEqual(harness.speechBackend.stopCalls, [.immediate])
        let snapshot = speech.snapshot()
        XCTAssertFalse(snapshot.speaking)
        XCTAssertNil(snapshot.currentUtteranceID)
        XCTAssertNil(snapshot.lastEventKind)
        XCTAssertNil(snapshot.lastAudioEndID)
        XCTAssertNil(snapshot.lastStopReason)
        XCTAssertNil(snapshot.lastError)
        XCTAssertEqual(snapshot.completed, 0)
        XCTAssertEqual(snapshot.cancelled, 0)
        XCTAssertEqual(snapshot.failed, 0)

        let next = try speech.speak(SpeechRequest(text: "two"))
        XCTAssertEqual(next.utteranceID, "speech-1")
        XCTAssertEqual(next.audioEndID, "system-1")
    }
}
