import Foundation
@testable import GoldendiveNativeCore

final class FakeAudioPermissionProbe: AudioPermissionProbing, @unchecked Sendable {
    private let lock = NSLock()
    private var state: AudioPermissionState
    private var pendingCompletion: (@Sendable (Bool) -> Void)?

    var requestResult = true
    var requestUpdatesState = true
    var autoResolveRequest = true
    private(set) var requestCalls = 0
    private(set) var preflightCalls = 0

    init(state: AudioPermissionState = .granted) {
        self.state = state
    }

    func recordPermission() -> AudioPermissionState {
        lock.lock()
        defer { lock.unlock() }
        preflightCalls += 1
        return state
    }

    func requestRecordPermission(_ completion: @escaping @Sendable (Bool) -> Void) {
        lock.lock()
        requestCalls += 1
        let auto = autoResolveRequest
        let result = requestResult
        let updates = requestUpdatesState
        if auto, updates {
            state = result ? .granted : .denied
        }
        if !auto {
            pendingCompletion = completion
        }
        lock.unlock()
        if auto {
            completion(result)
        }
    }

    func resolvePending(_ granted: Bool) {
        lock.lock()
        let completion = pendingCompletion
        pendingCompletion = nil
        if requestUpdatesState {
            state = granted ? .granted : .denied
        }
        lock.unlock()
        completion?(granted)
    }

    func setState(_ newState: AudioPermissionState) {
        lock.lock()
        state = newState
        lock.unlock()
    }
}

final class FakeAudioCaptureBackend: AudioCaptureBackend, @unchecked Sendable {
    var onBuffer: ((CapturedInputBuffer) -> Void)?
    var onConfigurationChange: (() -> Void)?
    var onInterruption: ((Bool) -> Void)?

    private let lock = NSLock()
    private var running = false
    private var starts: [AudioFormat] = []
    private var stops = 0
    var startError: Error?

    var isRunning: Bool {
        lock.lock()
        defer { lock.unlock() }
        return running
    }

    var startCalls: [AudioFormat] {
        lock.lock()
        defer { lock.unlock() }
        return starts
    }

    var stopCalls: Int {
        lock.lock()
        defer { lock.unlock() }
        return stops
    }

    func start(format: AudioFormat) throws {
        lock.lock()
        starts.append(format)
        let error = startError
        lock.unlock()
        if let error { throw error }
        lock.lock()
        running = true
        lock.unlock()
    }

    func stop() {
        lock.lock()
        stops += 1
        running = false
        lock.unlock()
    }

    func emit(_ buffer: CapturedInputBuffer) {
        onBuffer?(buffer)
    }

    func emitConfigurationChange() {
        onConfigurationChange?()
    }

    func emitInterruption(_ began: Bool) {
        onInterruption?(began)
    }
}

final class FakeAudioPlaybackBackend: AudioPlaybackBackend, @unchecked Sendable {
    var onEvent: ((AudioPlaybackBackendEvent) -> Void)?

    private let lock = NSLock()
    private var running = false
    private var starts: [AudioFormat] = []
    private(set) var enqueued: [(frame: AudioPcmFrame, token: UInt64)] = []
    private(set) var playCalls = 0
    private(set) var pauseCalls = 0
    private(set) var stopCalls = 0
    private(set) var volumes: [Float] = []
    var startError: Error?
    var enqueueError: Error?
    var enqueueErrorAfter: Int?
    var playError: Error?

    var isRunning: Bool {
        lock.lock()
        defer { lock.unlock() }
        return running
    }

    var startCalls: [AudioFormat] {
        lock.lock()
        defer { lock.unlock() }
        return starts
    }

    func start(format: AudioFormat) throws {
        lock.lock()
        starts.append(format)
        let error = startError
        lock.unlock()
        if let error { throw error }
        lock.lock()
        running = true
        lock.unlock()
    }

    func enqueue(_ frame: AudioPcmFrame, token: UInt64) throws {
        lock.lock()
        var error = enqueueError
        if error == nil, let after = enqueueErrorAfter, enqueued.count >= after {
            error = AudioError.failed("fake enqueue failure")
        }
        if error == nil {
            enqueued.append((frame, token))
        }
        lock.unlock()
        if let error { throw error }
    }

    func play() throws {
        lock.lock()
        playCalls += 1
        let error = playError
        lock.unlock()
        if let error { throw error }
    }

    func pause() {
        lock.lock()
        pauseCalls += 1
        lock.unlock()
    }

    func stop() {
        lock.lock()
        stopCalls += 1
        running = false
        lock.unlock()
    }

    func setVolume(_ volume: Float) {
        lock.lock()
        volumes.append(volume)
        lock.unlock()
    }

    func complete(seq: UInt64, token: UInt64? = nil) {
        let resolved = token ?? enqueued.last?.token ?? 0
        onEvent?(.frameCompleted(token: resolved, seq: seq))
    }

    func completeAll() {
        let items = enqueued
        for item in items {
            onEvent?(.frameCompleted(token: item.token, seq: item.frame.seq))
        }
    }

    func emitInterrupted() {
        onEvent?(.interrupted)
    }

    func emitFailed(_ message: String) {
        onEvent?(.failed(message))
    }
}

final class FakeSpeechBackend: SpeechSynthesizerBackend, @unchecked Sendable {
    var onEvent: ((SpeechEvent) -> Void)?

    private let lock = NSLock()
    private var voices: [SpeechVoice]
    private var speaking = false
    private var speaks: [SpeechUtteranceSpec] = []
    private var stops: [SpeechBoundary] = []
    private(set) var stopReturn = true
    var speakError: Error?
    var autoFinishOnSpeak = false

    static let defaultVoices: [SpeechVoice] = [
        SpeechVoice(
            id: "com.apple.voice.compact.en-US.Samantha",
            name: "Samantha", language: "en-US", quality: "default"
        ),
        SpeechVoice(
            id: "com.apple.voice.enhanced.en-GB.Daniel",
            name: "Daniel", language: "en-GB", quality: "enhanced"
        ),
        SpeechVoice(
            id: "com.apple.voice.compact.zh-CN.Tingting",
            name: "Tingting", language: "zh-CN", quality: "default"
        ),
        SpeechVoice(
            id: "com.apple.voice.compact.ja-JP.Kyoko",
            name: "Kyoko", language: "ja-JP", quality: "default"
        )
    ]

    init(voices: [SpeechVoice] = FakeSpeechBackend.defaultVoices) {
        self.voices = voices
    }

    var isSpeaking: Bool {
        lock.lock()
        defer { lock.unlock() }
        return speaking
    }

    var availableVoices: [SpeechVoice] {
        lock.lock()
        defer { lock.unlock() }
        return voices
    }

    var speakCalls: [SpeechUtteranceSpec] {
        lock.lock()
        defer { lock.unlock() }
        return speaks
    }

    var stopCalls: [SpeechBoundary] {
        lock.lock()
        defer { lock.unlock() }
        return stops
    }

    func speak(_ spec: SpeechUtteranceSpec) throws {
        lock.lock()
        let error = speakError
        let finishNow = autoFinishOnSpeak
        if error == nil {
            speaks.append(spec)
            speaking = !finishNow
        }
        lock.unlock()
        if let error { throw error }
        if finishNow {
            onEvent?(SpeechEvent(kind: .finished, utteranceID: spec.utteranceID))
        }
    }

    func stop(boundary: SpeechBoundary) -> Bool {
        lock.lock()
        stops.append(boundary)
        let result = stopReturn
        if result { speaking = false }
        lock.unlock()
        return result
    }

    func emit(_ event: SpeechEvent) {
        onEvent?(event)
    }
}

struct AudioHarness {
    let permission: FakeAudioPermissionProbe
    let captureBackend: FakeAudioCaptureBackend
    let playbackBackend: FakeAudioPlaybackBackend
    let speechBackend: FakeSpeechBackend
    let session: StubSessionProbe
    let service: AudioService
}

func makeAudioHarness(
    permission: AudioPermissionState = .granted,
    session: SessionStatus = SessionStatus(block: nil),
    voices: [SpeechVoice] = FakeSpeechBackend.defaultVoices,
    captureConfig: AudioCaptureConfig = .default,
    playbackConfig: AudioPlaybackConfig = .default
) -> AudioHarness {
    let permissionProbe = FakeAudioPermissionProbe(state: permission)
    let captureBackend = FakeAudioCaptureBackend()
    let playbackBackend = FakeAudioPlaybackBackend()
    let speechBackend = FakeSpeechBackend(voices: voices)
    let sessionProbe = StubSessionProbe(status: session)
    let service = AudioService(
        permission: permissionProbe,
        captureBackend: captureBackend,
        playbackBackend: playbackBackend,
        speechBackend: speechBackend,
        session: sessionProbe,
        captureConfig: captureConfig,
        playbackConfig: playbackConfig
    )
    return AudioHarness(
        permission: permissionProbe,
        captureBackend: captureBackend,
        playbackBackend: playbackBackend,
        speechBackend: speechBackend,
        session: sessionProbe,
        service: service
    )
}

func audioTestSession(
    _ harness: AudioHarness, token: String? = nil, pid: Int = 4242
) -> HelperSession {
    HelperSession(
        pid: pid,
        version: "test-version",
        auth: HelperAuth(token: token),
        permissions: StubPermissions(
            status: PermissionStatus(accessibility: true, screenRecording: true)
        ),
        audio: harness.service,
        session: harness.session
    )
}

func pcmBase64(_ samples: [Int16]) -> String {
    PCMConversion.pcm16LE(from: samples).base64EncodedString()
}

func decodeBase64(_ value: Any?) -> [Int16]? {
    guard let text = value as? String, let data = Data(base64Encoded: text) else { return nil }
    return PCMConversion.samplesFromPCM16LE(data)
}
