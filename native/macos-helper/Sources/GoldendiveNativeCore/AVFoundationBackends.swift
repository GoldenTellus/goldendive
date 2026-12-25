import AppKit
import AVFoundation
import Foundation

// MARK: - Permission probe

/// Real microphone TCC preflight/request via `AVCaptureDevice`. `recordPermission`
/// is read-only; only an explicit `requestRecordPermission` may show the macOS
/// prompt. Requests should be initiated by the bundled app process that owns
/// `NSMicrophoneUsageDescription` (see README).
public struct SystemAudioPermissionProbe: AudioPermissionProbing {
    public init() {}

    public func recordPermission() -> AudioPermissionState {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized: return .granted
        case .denied: return .denied
        case .restricted: return .restricted
        case .notDetermined: return .undetermined
        @unknown default: return .denied
        }
    }

    public func requestRecordPermission(_ completion: @escaping @Sendable (Bool) -> Void) {
        AVCaptureDevice.requestAccess(for: .audio) { granted in
            completion(granted)
        }
    }
}

// MARK: - Shared PCM buffer helpers

private func extractFloatChannels(_ buffer: AVAudioPCMBuffer) -> [[Float]]? {
    let frames = Int(buffer.frameLength)
    guard frames > 0 else { return [] }
    let channelCount = Int(buffer.format.channelCount)
    guard channelCount > 0 else { return nil }
    switch buffer.format.commonFormat {
    case .pcmFormatFloat32:
        guard let data = buffer.floatChannelData else { return nil }
        return (0..<channelCount).map { channel in
            Array(UnsafeBufferPointer(start: data[channel], count: frames))
        }
    case .pcmFormatInt16:
        guard let data = buffer.int16ChannelData else { return nil }
        return (0..<channelCount).map { channel in
            (0..<frames).map { Float(data[channel][$0]) / 32_768.0 }
        }
    case .pcmFormatInt32:
        guard let data = buffer.int32ChannelData else { return nil }
        return (0..<channelCount).map { channel in
            (0..<frames).map { Float(data[channel][$0]) / 2_147_483_648.0 }
        }
    default:
        return nil
    }
}

private final class AudioConverterInputBox: @unchecked Sendable {
    private var buffer: AVAudioPCMBuffer?

    init(buffer: AVAudioPCMBuffer) {
        self.buffer = buffer
    }

    func take() -> AVAudioPCMBuffer? {
        let next = buffer
        buffer = nil
        return next
    }
}

/// Converts the hardware input buffer to mono float at the target sample rate
/// using `AVAudioConverter` (anti-aliased resampling). If conversion cannot be
/// prepared or fails, the raw mono samples are returned with their actual rate
/// so the capture service falls back to its pure resampler.
private final class AVAudioInputConverter: @unchecked Sendable {
    let sourceRate: UInt32
    let targetRate: UInt32
    private let sourceMonoFormat: AVAudioFormat
    private let targetMonoFormat: AVAudioFormat
    private let converter: AVAudioConverter?

    init?(sourceFormat: AVAudioFormat, targetRate: UInt32) {
        guard sourceFormat.sampleRate > 0,
              let sourceMono = AVAudioFormat(
                  commonFormat: .pcmFormatFloat32,
                  sampleRate: sourceFormat.sampleRate,
                  channels: 1,
                  interleaved: false
              ),
              let targetMono = AVAudioFormat(
                  commonFormat: .pcmFormatFloat32,
                  sampleRate: Double(targetRate),
                  channels: 1,
                  interleaved: false
              ) else { return nil }
        self.sourceMonoFormat = sourceMono
        self.targetMonoFormat = targetMono
        self.sourceRate = UInt32(sourceFormat.sampleRate.rounded())
        self.targetRate = targetRate
        if abs(sourceFormat.sampleRate - Double(targetRate)) > 0.5 {
            self.converter = AVAudioConverter(from: sourceMono, to: targetMono)
        } else {
            self.converter = nil
        }
    }

    func convert(buffer: AVAudioPCMBuffer) -> (samples: [Float], rate: UInt32)? {
        guard let channels = extractFloatChannels(buffer) else { return nil }
        let mono = PCMConversion.monoFloat(fromChannels: channels)
        guard !mono.isEmpty else { return ([], targetRate) }
        guard let converter, sourceRate != targetRate else { return (mono, targetRate) }
        guard let inputBuffer = AVAudioPCMBuffer(
            pcmFormat: sourceMonoFormat, frameCapacity: AVAudioFrameCount(mono.count)
        ) else { return (mono, sourceRate) }
        inputBuffer.frameLength = AVAudioFrameCount(mono.count)
        if let destination = inputBuffer.floatChannelData?[0] {
            for index in 0..<mono.count { destination[index] = mono[index] }
        }
        let ratio = Double(targetRate) / Double(sourceRate)
        let capacity = AVAudioFrameCount(max(16.0, (Double(mono.count) * ratio).rounded(.up) + 16))
        guard let outputBuffer = AVAudioPCMBuffer(
            pcmFormat: targetMonoFormat, frameCapacity: capacity
        ) else { return (mono, sourceRate) }
        let box = AudioConverterInputBox(buffer: inputBuffer)
        var error: NSError?
        let status = converter.convert(to: outputBuffer, error: &error) { _, outStatus in
            if let next = box.take() {
                outStatus.pointee = .haveData
                return next
            }
            outStatus.pointee = .noDataNow
            return nil
        }
        if status == .error || error != nil {
            return (mono, sourceRate)
        }
        let count = Int(outputBuffer.frameLength)
        guard count > 0, let source = outputBuffer.floatChannelData?[0] else {
            return ([], targetRate)
        }
        return (Array(UnsafeBufferPointer(start: source, count: count)), targetRate)
    }
}

// MARK: - Capture backend

/// `AVAudioEngine` microphone capture backend. The engine is created lazily on
/// `start(format:)`; taps convert hardware float buffers into mono PCM16 frames
/// by handing buffers to the capture service (which owns conversion/queueing).
public final class AVAudioCaptureBackend: AudioCaptureBackend, @unchecked Sendable {
    private struct ObserverEntry {
        let center: NotificationCenter
        let token: NSObjectProtocol
    }

    private let lock = NSRecursiveLock()
    private var engine: AVAudioEngine?
    private var inputNode: AVAudioInputNode?
    private var pipeline: AVAudioInputConverter?
    private var running = false
    private var observers: [ObserverEntry] = []
    private var distributedObservers: [NSObjectProtocol] = []
    private var bufferHandler: ((CapturedInputBuffer) -> Void)?
    private var configChangeHandler: (() -> Void)?
    private var interruptionHandler: ((Bool) -> Void)?

    public init() {}

    public var onBuffer: ((CapturedInputBuffer) -> Void)? {
        get {
            lock.lock()
            defer { lock.unlock() }
            return bufferHandler
        }
        set {
            lock.lock()
            bufferHandler = newValue
            lock.unlock()
        }
    }

    public var onConfigurationChange: (() -> Void)? {
        get {
            lock.lock()
            defer { lock.unlock() }
            return configChangeHandler
        }
        set {
            lock.lock()
            configChangeHandler = newValue
            lock.unlock()
        }
    }

    public var onInterruption: ((Bool) -> Void)? {
        get {
            lock.lock()
            defer { lock.unlock() }
            return interruptionHandler
        }
        set {
            lock.lock()
            interruptionHandler = newValue
            lock.unlock()
        }
    }

    public var isRunning: Bool {
        lock.lock()
        defer { lock.unlock() }
        return running
    }

    public func start(format: AudioFormat) throws {
        lock.lock()
        if running {
            lock.unlock()
            return
        }
        lock.unlock()
        try format.validate()

        let engine = AVAudioEngine()
        let input = engine.inputNode
        let inputFormat = input.outputFormat(forBus: 0)
        guard inputFormat.sampleRate > 0, inputFormat.channelCount > 0 else {
            throw AudioError.failed("no audio input device is available")
        }
        guard let pipeline = AVAudioInputConverter(
            sourceFormat: inputFormat, targetRate: format.sampleRateHz
        ) else {
            throw AudioError.failed("could not prepare audio input conversion")
        }
        input.installTap(
            onBus: 0, bufferSize: 1024, format: inputFormat
        ) { [weak self] buffer, _ in
            guard let self, let converted = pipeline.convert(buffer: buffer) else { return }
            self.emitBuffer(
                CapturedInputBuffer(channels: [converted.samples], sampleRateHz: converted.rate)
            )
        }
        engine.prepare()
        do {
            try engine.start()
        } catch {
            input.removeTap(onBus: 0)
            let message = HelperText.sanitize(String(describing: error), limit: 140)
            throw AudioError.failed("audio input failed to start: \(message)")
        }

        lock.lock()
        if running {
            lock.unlock()
            input.removeTap(onBus: 0)
            engine.stop()
            return
        }
        self.engine = engine
        self.inputNode = input
        self.pipeline = pipeline
        self.running = true
        registerObserversLocked(engine: engine)
        lock.unlock()
    }

    public func stop() {
        lock.lock()
        let engine = self.engine
        let input = self.inputNode
        self.engine = nil
        self.inputNode = nil
        self.pipeline = nil
        self.running = false
        removeObserversLocked()
        lock.unlock()
        if let input {
            input.removeTap(onBus: 0)
        }
        if let engine {
            engine.stop()
        }
    }

    // MARK: private

    private func registerObserversLocked(engine: AVAudioEngine) {
        let center = NotificationCenter.default
        let token = center.addObserver(
            forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil
        ) { [weak self] _ in
            self?.emitConfigurationChange()
        }
        observers.append(ObserverEntry(center: center, token: token))

        let workspace = NSWorkspace.shared.notificationCenter
        let sleepToken = workspace.addObserver(
            forName: NSWorkspace.willSleepNotification, object: nil, queue: nil
        ) { [weak self] _ in
            self?.emitInterruption(true)
        }
        observers.append(ObserverEntry(center: workspace, token: sleepToken))
        let wakeToken = workspace.addObserver(
            forName: NSWorkspace.didWakeNotification, object: nil, queue: nil
        ) { [weak self] _ in
            self?.emitInterruption(false)
        }
        observers.append(ObserverEntry(center: workspace, token: wakeToken))

        let distributed = DistributedNotificationCenter.default()
        distributedObservers.append(
            distributed.addObserver(
                forName: Notification.Name("com.apple.screenIsLocked"), object: nil, queue: nil
            ) { [weak self] _ in
                self?.emitInterruption(true)
            }
        )
        distributedObservers.append(
            distributed.addObserver(
                forName: Notification.Name("com.apple.screenIsUnlocked"), object: nil, queue: nil
            ) { [weak self] _ in
                self?.emitInterruption(false)
            }
        )
    }

    private func removeObserversLocked() {
        for entry in observers {
            entry.center.removeObserver(entry.token)
        }
        observers.removeAll()
        let distributed = DistributedNotificationCenter.default()
        for token in distributedObservers {
            distributed.removeObserver(token)
        }
        distributedObservers.removeAll()
    }

    private func emitBuffer(_ buffer: CapturedInputBuffer) {
        lock.lock()
        let handler = bufferHandler
        lock.unlock()
        handler?(buffer)
    }

    private func emitConfigurationChange() {
        lock.lock()
        let handler = configChangeHandler
        lock.unlock()
        handler?()
    }

    private func emitInterruption(_ began: Bool) {
        lock.lock()
        let handler = interruptionHandler
        lock.unlock()
        handler?(began)
    }
}

// MARK: - Playback backend

/// `AVAudioPlayerNode` + `AVAudioEngine` playback backend. PCM16 frames are
/// converted to float32 buffers and scheduled on the player; `dataPlayedBack`
/// completions report per-frame progress back to the playback service.
public final class AVAudioPlaybackBackend: AudioPlaybackBackend, @unchecked Sendable {
    private struct ObserverEntry {
        let center: NotificationCenter
        let token: NSObjectProtocol
    }

    private let lock = NSRecursiveLock()
    private var engine: AVAudioEngine?
    private var player: AVAudioPlayerNode?
    private var playerFormat: AVAudioFormat?
    private var targetFormat: AudioFormat?
    private var running = false
    private var volume: Float = 1.0
    private var observers: [ObserverEntry] = []
    private var distributedObservers: [NSObjectProtocol] = []
    private var eventHandler: ((AudioPlaybackBackendEvent) -> Void)?

    public init() {}

    public var onEvent: ((AudioPlaybackBackendEvent) -> Void)? {
        get {
            lock.lock()
            defer { lock.unlock() }
            return eventHandler
        }
        set {
            lock.lock()
            eventHandler = newValue
            lock.unlock()
        }
    }

    public var isRunning: Bool {
        lock.lock()
        defer { lock.unlock() }
        return running
    }

    public func start(format: AudioFormat) throws {
        lock.lock()
        defer { lock.unlock() }
        if running, targetFormat == format, engine != nil { return }
        if engine != nil { stopLocked() }
        try format.validate()
        guard let avFormat = AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: Double(format.sampleRateHz),
            channels: 1,
            interleaved: false
        ) else {
            throw AudioError.failed("could not prepare audio output format")
        }
        let engine = AVAudioEngine()
        let player = AVAudioPlayerNode()
        player.volume = volume
        engine.attach(player)
        engine.connect(player, to: engine.mainMixerNode, format: avFormat)
        engine.prepare()
        do {
            try engine.start()
        } catch {
            let message = HelperText.sanitize(String(describing: error), limit: 140)
            throw AudioError.failed("audio output failed to start: \(message)")
        }
        self.engine = engine
        self.player = player
        self.playerFormat = avFormat
        self.targetFormat = format
        self.running = true
        registerObserversLocked(engine: engine)
    }

    public func enqueue(_ frame: AudioPcmFrame, token: UInt64) throws {
        lock.lock()
        defer { lock.unlock() }
        guard running, let player, let avFormat = playerFormat, let targetFormat else {
            throw AudioError.failed("audio output is not started")
        }
        guard frame.sampleRateHz == targetFormat.sampleRateHz else {
            throw AudioError.invalidArgs("audio frame sample rate does not match active output")
        }
        guard !frame.samples.isEmpty else {
            throw AudioError.invalidArgs("audio frame is empty")
        }
        guard let buffer = AVAudioPCMBuffer(
            pcmFormat: avFormat, frameCapacity: AVAudioFrameCount(frame.samples.count)
        ) else {
            throw AudioError.failed("could not allocate audio output buffer")
        }
        buffer.frameLength = AVAudioFrameCount(frame.samples.count)
        if let channel = buffer.floatChannelData?[0] {
            for (index, sample) in frame.samples.enumerated() {
                channel[index] = Float(sample) / 32_768.0
            }
        }
        let seq = frame.seq
        player.scheduleBuffer(
            buffer, at: nil, options: [], completionCallbackType: .dataPlayedBack
        ) { [weak self] _ in
            self?.emit(.frameCompleted(token: token, seq: seq))
        }
    }

    public func play() throws {
        lock.lock()
        defer { lock.unlock() }
        guard let engine, let player, running else {
            throw AudioError.failed("audio output is not started")
        }
        if !engine.isRunning {
            do {
                try engine.start()
            } catch {
                let message = HelperText.sanitize(String(describing: error), limit: 140)
                throw AudioError.failed("audio output failed to start: \(message)")
            }
        }
        if !player.isPlaying {
            player.play()
        }
    }

    public func pause() {
        lock.lock()
        defer { lock.unlock() }
        player?.pause()
    }

    public func stop() {
        lock.lock()
        defer { lock.unlock() }
        stopLocked()
    }

    public func setVolume(_ volume: Float) {
        lock.lock()
        defer { lock.unlock() }
        let clamped = max(0, min(1, volume))
        self.volume = clamped
        player?.volume = clamped
    }

    // MARK: private

    private func stopLocked() {
        removeObserversLocked()
        player?.stop()
        engine?.stop()
        engine = nil
        player = nil
        playerFormat = nil
        targetFormat = nil
        running = false
    }

    private func registerObserversLocked(engine: AVAudioEngine) {
        let center = NotificationCenter.default
        let token = center.addObserver(
            forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil
        ) { [weak self] _ in
            self?.emit(.failed("audio output configuration changed"))
        }
        observers.append(ObserverEntry(center: center, token: token))

        let workspace = NSWorkspace.shared.notificationCenter
        let sleepToken = workspace.addObserver(
            forName: NSWorkspace.willSleepNotification, object: nil, queue: nil
        ) { [weak self] _ in
            self?.emit(.interrupted)
        }
        observers.append(ObserverEntry(center: workspace, token: sleepToken))
        let wakeToken = workspace.addObserver(
            forName: NSWorkspace.didWakeNotification, object: nil, queue: nil
        ) { [weak self] _ in
            _ = self
        }
        observers.append(ObserverEntry(center: workspace, token: wakeToken))

        let distributed = DistributedNotificationCenter.default()
        distributedObservers.append(
            distributed.addObserver(
                forName: Notification.Name("com.apple.screenIsLocked"), object: nil, queue: nil
            ) { [weak self] _ in
                self?.emit(.interrupted)
            }
        )
        distributedObservers.append(
            distributed.addObserver(
                forName: Notification.Name("com.apple.screenIsUnlocked"), object: nil, queue: nil
            ) { [weak self] _ in
                _ = self
            }
        )
    }

    private func removeObserversLocked() {
        for entry in observers {
            entry.center.removeObserver(entry.token)
        }
        observers.removeAll()
        let distributed = DistributedNotificationCenter.default()
        for token in distributedObservers {
            distributed.removeObserver(token)
        }
        distributedObservers.removeAll()
    }

    private func emit(_ event: AudioPlaybackBackendEvent) {
        lock.lock()
        let handler = eventHandler
        lock.unlock()
        handler?(event)
    }
}

// MARK: - Speech backend

/// Real `AVSpeechSynthesizer` backend. Utterance callbacks map to
/// `SpeechEvent` started/finished/cancelled/error; unsupported voices/languages
/// fail closed with `SpeechError.unsupported`.
public final class AVSpeechBackend: NSObject, SpeechSynthesizerBackend, AVSpeechSynthesizerDelegate, @unchecked Sendable {
    private let lock = NSRecursiveLock()
    private var synthesizer: AVSpeechSynthesizer?
    private var activeUtterances: [ObjectIdentifier: String] = [:]
    private var eventHandler: ((SpeechEvent) -> Void)?

    public override init() {
        super.init()
    }

    public var onEvent: ((SpeechEvent) -> Void)? {
        get {
            lock.lock()
            defer { lock.unlock() }
            return eventHandler
        }
        set {
            lock.lock()
            eventHandler = newValue
            lock.unlock()
        }
    }

    public var isSpeaking: Bool {
        lock.lock()
        defer { lock.unlock() }
        return synthesizer?.isSpeaking ?? false
    }

    public var availableVoices: [SpeechVoice] {
        AVSpeechSynthesisVoice.speechVoices().map { voice in
            SpeechVoice(
                id: voice.identifier,
                name: voice.name,
                language: voice.language,
                quality: Self.qualityName(voice.quality)
            )
        }
    }

    public func speak(_ spec: SpeechUtteranceSpec) throws {
        lock.lock()
        defer { lock.unlock() }
        guard !spec.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw SpeechError.emptyText
        }
        if synthesizer == nil {
            let created = AVSpeechSynthesizer()
            created.delegate = self
            synthesizer = created
        }
        let utterance = AVSpeechUtterance(string: spec.text)
        if let identifier = spec.voiceIdentifier {
            guard let voice = AVSpeechSynthesisVoice(identifier: identifier) else {
                throw SpeechError.unsupported("voice is not available")
            }
            utterance.voice = voice
        } else if let language = spec.language {
            guard let voice = AVSpeechSynthesisVoice(language: language) else {
                throw SpeechError.unsupported("language is not available")
            }
            utterance.voice = voice
        }
        utterance.rate = max(
            AVSpeechUtteranceMinimumSpeechRate,
            min(AVSpeechUtteranceMaximumSpeechRate, spec.rate)
        )
        utterance.pitchMultiplier = max(0.5, min(2.0, spec.pitch))
        utterance.volume = max(0, min(1, spec.volume))
        activeUtterances[ObjectIdentifier(utterance)] = spec.utteranceID
        if synthesizer?.isSpeaking == true {
            _ = synthesizer?.stopSpeaking(at: .immediate)
        }
        synthesizer?.speak(utterance)
    }

    public func stop(boundary: SpeechBoundary) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let synthesizer else { return false }
        let stopped = synthesizer.stopSpeaking(
            at: boundary == .immediate ? .immediate : .word
        )
        if !stopped {
            activeUtterances.removeAll()
        }
        return stopped
    }

    // MARK: AVSpeechSynthesizerDelegate

    public func speechSynthesizer(
        _ synthesizer: AVSpeechSynthesizer, didStart utterance: AVSpeechUtterance
    ) {
        emit(kind: .started, utterance: utterance, remove: false)
    }

    public func speechSynthesizer(
        _ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance
    ) {
        emit(kind: .finished, utterance: utterance, remove: true)
    }

    public func speechSynthesizer(
        _ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance
    ) {
        emit(kind: .cancelled, utterance: utterance, remove: true)
    }

    // MARK: private

    private func emit(kind: SpeechEventKind, utterance: AVSpeechUtterance, remove: Bool) {
        lock.lock()
        let key = ObjectIdentifier(utterance)
        let utteranceID = activeUtterances[key]
        if remove { activeUtterances.removeValue(forKey: key) }
        let handler = eventHandler
        lock.unlock()
        guard let utteranceID else { return }
        handler?(SpeechEvent(kind: kind, utteranceID: utteranceID))
    }

    private static func qualityName(_ quality: AVSpeechSynthesisVoiceQuality) -> String {
        switch quality {
        case .default: return "default"
        case .enhanced: return "enhanced"
        case .premium: return "premium"
        @unknown default: return "unknown"
        }
    }
}
