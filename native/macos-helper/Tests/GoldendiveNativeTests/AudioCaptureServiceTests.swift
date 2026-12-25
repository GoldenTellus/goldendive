import XCTest
@testable import GoldendiveNativeCore

final class AudioCaptureServiceTests: XCTestCase {
    func testStartFailsClosedOnPermissionWithoutPrompting() {
        for (state, needle) in [
            (AudioPermissionState.undetermined, "audio.permission.request"),
            (.denied, "denied"),
            (.restricted, "restricted")
        ] {
            let harness = makeAudioHarness(permission: state)
            XCTAssertThrowsError(try harness.service.capture.start()) { error in
                guard let audio = error as? AudioError,
                      case .permission(let message) = audio else {
                    return XCTFail("expected permission error, got \(error)")
                }
                XCTAssertTrue(message.contains(needle), message)
            }
            XCTAssertEqual(harness.captureBackend.startCalls.count, 0)
            XCTAssertEqual(harness.service.capture.currentState, .idle)
            XCTAssertEqual(harness.permission.requestCalls, 0, "start must never prompt")
        }
    }

    func testStartFailsClosedOnLockedSessionAndInvalidConfig() {
        let locked = makeAudioHarness(
            permission: .granted, session: SessionStatus(block: .locked)
        )
        XCTAssertThrowsError(try locked.service.capture.start()) { error in
            guard let audio = error as? AudioError,
                  case .sessionLocked(let message) = audio else {
                return XCTFail("expected sessionLocked, got \(error)")
            }
            XCTAssertEqual(message, SessionBlock.locked.message)
            XCTAssertEqual(AudioError.sessionLocked(message).helperError().code, "screen_locked")
        }
        XCTAssertEqual(locked.captureBackend.startCalls.count, 0)

        let invalid = makeAudioHarness(permission: .granted)
        XCTAssertThrowsError(try invalid.service.capture.start(
            config: AudioCaptureConfig(frameMs: 0)
        )) { error in
            guard let audio = error as? AudioError, case .invalidArgs = audio else {
                return XCTFail("expected invalidArgs, got \(error)")
            }
        }
        XCTAssertEqual(invalid.captureBackend.startCalls.count, 0)
    }

    func testStartConsumeDrainAndStopFlushPartialFrame() throws {
        let harness = makeAudioHarness(permission: .granted)
        let service = harness.service.capture
        let snapshot = try service.start()
        XCTAssertEqual(snapshot.state, .running)
        XCTAssertTrue(snapshot.active)
        XCTAssertEqual(snapshot.sampleRateHz, 24_000)
        XCTAssertEqual(snapshot.frameMs, 20)
        XCTAssertEqual(snapshot.frameSamples, 480)
        XCTAssertEqual(snapshot.maxQueueFrames, 64)
        XCTAssertEqual(harness.captureBackend.startCalls.map(\.sampleRateHz), [24_000])

        XCTAssertThrowsError(try service.start()) { error in
            guard let audio = error as? AudioError, case .busy = audio else {
                return XCTFail("expected busy, got \(error)")
            }
        }

        let samples = Array(repeating: Float(0.5), count: 480)
        _ = service.consume(CapturedInputBuffer(channels: [samples], sampleRateHz: 24_000))
        let first = try service.drain(maxFrames: 32, maxBytes: 65_536)
        XCTAssertEqual(first.frameCount, 1)
        XCTAssertEqual(first.sampleCount, 480)
        XCTAssertEqual(first.byteCount, 960)
        XCTAssertEqual(first.frames[0].seq, 0)
        XCTAssertEqual(first.frames[0].timestampMs, 0)
        XCTAssertEqual(first.frames[0].samples, Array(repeating: 16_384, count: 480))
        XCTAssertEqual(first.frames[0].rmsNormalized, 0.5, accuracy: 0.001)
        XCTAssertEqual(first.remainingFrames, 0)

        // A partial tail is retained until stop() flushes it as a short frame.
        _ = service.consume(
            CapturedInputBuffer(channels: [Array(repeating: 0.25, count: 240)], sampleRateHz: 24_000)
        )
        XCTAssertEqual(service.snapshot().queuedFrames, 0)
        let stopped = service.stop()
        XCTAssertTrue(stopped.stopped)
        XCTAssertEqual(stopped.partialSamplesFlushed, 240)
        XCTAssertEqual(stopped.snapshot.state, .idle)
        XCTAssertFalse(stopped.snapshot.active)
        XCTAssertEqual(harness.captureBackend.stopCalls, 1)
        XCTAssertEqual(stopped.snapshot.framesCaptured, 2)
        XCTAssertEqual(stopped.snapshot.samplesCaptured, 720)
        XCTAssertEqual(stopped.snapshot.bytesCaptured, 1_440)

        let tail = try service.drain(maxFrames: 32, maxBytes: 65_536)
        XCTAssertEqual(tail.frameCount, 1)
        XCTAssertEqual(tail.frames[0].seq, 1)
        XCTAssertEqual(tail.frames[0].timestampMs, 20)
        XCTAssertEqual(tail.frames[0].samples.count, 240)
        XCTAssertEqual(tail.frames[0].samples.first, 8_192)

        XCTAssertFalse(service.stop().stopped)
        XCTAssertEqual(harness.captureBackend.stopCalls, 1)
        // Consume while idle is ignored.
        XCTAssertEqual(
            service.consume(CapturedInputBuffer(channels: [samples], sampleRateHz: 24_000)), []
        )
    }

    func testCustomRateDownmixResampleAndStreamingChunks() throws {
        let harness = makeAudioHarness(permission: .granted)
        let service = harness.service.capture
        let config = AudioCaptureConfig(
            format: AudioFormat(sampleRateHz: 16_000), frameMs: 10, maxQueueFrames: 16
        )
        let snapshot = try service.start(config: config)
        XCTAssertEqual(snapshot.sampleRateHz, 16_000)
        XCTAssertEqual(snapshot.frameSamples, 160)
        XCTAssertTrue(snapshot.active)

        // 48 kHz stereo for 10 ms (480 frames) downmixes to mono and resamples to 16 kHz (160).
        let left = Array(repeating: Float(0.5), count: 480)
        let right = Array(repeating: Float(0.25), count: 480)
        let frames = service.consume(
            CapturedInputBuffer(channels: [left, right], sampleRateHz: 48_000)
        )
        XCTAssertEqual(frames.count, 1)
        XCTAssertEqual(frames[0].samples.count, 160)
        XCTAssertEqual(frames[0].seq, 0)
        XCTAssertEqual(frames[0].timestampMs, 0)
        // Mono average 0.375 -> 0.375 * 32767 ≈ 12288 (linear interpolation of constants).
        XCTAssertEqual(frames[0].samples.first, 12_288)

        // Arbitrary chunk boundaries assemble fixed 160-sample frames with timestamps.
        _ = service.consume(
            CapturedInputBuffer(channels: [Array(repeating: 0.5, count: 1_000)], sampleRateHz: 16_000)
        )
        let drained = try service.drain(maxFrames: 100, maxBytes: 65_536)
        // First frame was still queued; 1000 samples add 6 frames (960) + 40 buffered.
        XCTAssertEqual(drained.frameCount, 7)
        XCTAssertEqual(drained.frames.last?.seq, 6)
        XCTAssertEqual(drained.frames.last?.timestampMs, 60) // 6 * 10 ms
        XCTAssertEqual(service.snapshot().queuedFrames, 0)
    }

    func testBoundedQueueBackpressurePolicies() throws {
        let frameSamples = 480
        let oneChunk = CapturedInputBuffer(
            channels: [Array(repeating: Float(0.1), count: frameSamples * 5)],
            sampleRateHz: 24_000
        )

        let dropOldest = makeAudioHarness(permission: .granted)
        var observed: [UInt64] = []
        dropOldest.service.capture.onFrame = { observed.append($0.seq) }
        _ = try dropOldest.service.capture.start(
            config: AudioCaptureConfig(maxQueueFrames: 2, overflowPolicy: .dropOldest)
        )
        _ = dropOldest.service.capture.consume(oneChunk)
        let oldestDrain = try dropOldest.service.capture.drain(maxFrames: 10, maxBytes: 65_536)
        XCTAssertEqual(oldestDrain.frames.map(\.seq), [3, 4])
        XCTAssertEqual(observed, [0, 1, 2, 3, 4])
        let oldestSnapshot = dropOldest.service.capture.snapshot()
        XCTAssertEqual(oldestSnapshot.framesCaptured, 5)
        XCTAssertEqual(oldestSnapshot.framesDropped, 3)
        XCTAssertEqual(oldestSnapshot.queuedFrames, 0)

        let dropNewest = makeAudioHarness(permission: .granted)
        _ = try dropNewest.service.capture.start(
            config: AudioCaptureConfig(maxQueueFrames: 2, overflowPolicy: .dropNewest)
        )
        _ = dropNewest.service.capture.consume(oneChunk)
        let newestDrain = try dropNewest.service.capture.drain(maxFrames: 10, maxBytes: 65_536)
        XCTAssertEqual(newestDrain.frames.map(\.seq), [0, 1])
        XCTAssertEqual(dropNewest.service.capture.snapshot().framesDropped, 3)

        let reject = makeAudioHarness(permission: .granted)
        _ = try reject.service.capture.start(
            config: AudioCaptureConfig(maxQueueFrames: 1, overflowPolicy: .reject)
        )
        _ = reject.service.capture.consume(oneChunk)
        let rejectDrain = try reject.service.capture.drain(maxFrames: 10, maxBytes: 65_536)
        XCTAssertEqual(rejectDrain.frames.map(\.seq), [0])
        XCTAssertEqual(reject.service.capture.snapshot().framesDropped, 4)
    }

    func testCancelDiscardsQueueAndPartial() throws {
        let harness = makeAudioHarness(permission: .granted)
        let service = harness.service.capture
        _ = try service.start(config: AudioCaptureConfig(frameMs: 20, maxQueueFrames: 8))
        _ = service.consume(
            CapturedInputBuffer(
                channels: [Array(repeating: Float(0.2), count: 480 + 100)],
                sampleRateHz: 24_000
            )
        )
        XCTAssertEqual(service.snapshot().queuedFrames, 1)
        let cancelled = service.cancel()
        XCTAssertTrue(cancelled.cancelled)
        XCTAssertTrue(cancelled.wasActive)
        XCTAssertEqual(cancelled.discardedFrames, 1)
        XCTAssertEqual(cancelled.discardedSamples, 480)
        XCTAssertEqual(cancelled.discardedBytes, 960)
        XCTAssertEqual(cancelled.partialSamplesDiscarded, 100)
        XCTAssertEqual(cancelled.snapshot.state, .idle)
        XCTAssertEqual(cancelled.snapshot.queuedFrames, 0)
        XCTAssertEqual(harness.captureBackend.stopCalls, 1)
        let drained = try service.drain(maxFrames: 10, maxBytes: 65_536)
        XCTAssertEqual(drained.frameCount, 0)

        let second = service.cancel()
        XCTAssertFalse(second.wasActive)
        XCTAssertEqual(harness.captureBackend.stopCalls, 1)
    }

    func testDrainBoundsAndValidation() throws {
        let harness = makeAudioHarness(permission: .granted)
        let service = harness.service.capture
        _ = try service.start(config: AudioCaptureConfig(maxQueueFrames: 16))
        _ = service.consume(
            CapturedInputBuffer(
                channels: [Array(repeating: Float(0.1), count: 480 * 4)],
                sampleRateHz: 24_000
            )
        )
        let two = try service.drain(maxFrames: 2, maxBytes: 65_536)
        XCTAssertEqual(two.frameCount, 2)
        XCTAssertEqual(two.remainingFrames, 2)
        XCTAssertEqual(two.sampleCount, 960)
        XCTAssertEqual(two.byteCount, 1_920)

        let oneByBytes = try service.drain(maxFrames: 10, maxBytes: 1_000)
        XCTAssertEqual(oneByBytes.frameCount, 1)
        XCTAssertEqual(oneByBytes.remainingFrames, 1)

        let tooSmall = try service.drain(maxFrames: 10, maxBytes: 900)
        XCTAssertEqual(tooSmall.frameCount, 0)
        XCTAssertEqual(tooSmall.remainingFrames, 1)

        let last = try service.drain(maxFrames: 10, maxBytes: 1_000)
        XCTAssertEqual(last.frameCount, 1)
        XCTAssertEqual(last.remainingFrames, 0)

        XCTAssertThrowsError(try service.drain(maxFrames: 0, maxBytes: 2))
        XCTAssertThrowsError(try service.drain(maxFrames: 1, maxBytes: 1))
        XCTAssertThrowsError(try service.drain(
            maxFrames: 1, maxBytes: AudioConstants.maxCaptureReadBytes + 1
        ))
    }

    func testConfigurationChangeRestartsAndFailureFailsClosed() throws {
        let harness = makeAudioHarness(permission: .granted)
        let service = harness.service.capture
        var errors: [AudioError] = []
        service.onError = { errors.append($0) }
        _ = try service.start()
        _ = service.consume(
            CapturedInputBuffer(channels: [Array(repeating: Float(0.1), count: 480)], sampleRateHz: 24_000)
        )
        harness.captureBackend.emitConfigurationChange()
        XCTAssertEqual(harness.captureBackend.startCalls.count, 2)
        XCTAssertEqual(harness.captureBackend.stopCalls, 1)
        let afterChange = service.snapshot()
        XCTAssertEqual(afterChange.state, .running)
        XCTAssertEqual(afterChange.deviceChanges, 1)
        XCTAssertEqual(afterChange.queuedFrames, 1)
        XCTAssertTrue(errors.isEmpty)

        harness.captureBackend.startError = AudioError.failed("no input device")
        harness.captureBackend.emitConfigurationChange()
        let failed = service.snapshot()
        XCTAssertEqual(failed.state, .failed)
        XCTAssertFalse(failed.active)
        XCTAssertEqual(failed.lastError, "no input device")
        XCTAssertEqual(errors.count, 1)
        XCTAssertEqual(errors[0].helperError().code, "failed")

        // Explicit restart after the device returns.
        harness.captureBackend.startError = nil
        let restarted = try service.start()
        XCTAssertEqual(restarted.state, .running)
        XCTAssertNil(restarted.lastError)
        XCTAssertEqual(restarted.framesCaptured, 0)
    }

    func testInterruptionStopsAndNeverAutoResumes() throws {
        let harness = makeAudioHarness(permission: .granted)
        let service = harness.service.capture
        var states: [AudioCaptureState] = []
        service.onStateChange = { states.append($0) }
        _ = try service.start()
        _ = service.consume(
            CapturedInputBuffer(
                channels: [Array(repeating: Float(0.1), count: 480 + 200)],
                sampleRateHz: 24_000
            )
        )
        harness.captureBackend.emitInterruption(true)
        let interrupted = service.snapshot()
        XCTAssertEqual(interrupted.state, .interrupted)
        XCTAssertFalse(interrupted.active)
        XCTAssertEqual(interrupted.interruptions, 1)
        XCTAssertEqual(interrupted.queuedFrames, 2) // full frame + flushed 200-sample tail
        XCTAssertEqual(harness.captureBackend.stopCalls, 1)
        XCTAssertEqual(states.last, .interrupted)

        harness.captureBackend.emitInterruption(false)
        XCTAssertEqual(service.currentState, .interrupted)
        XCTAssertEqual(harness.captureBackend.startCalls.count, 1)
        XCTAssertEqual(
            service.consume(CapturedInputBuffer(channels: [[0.1]], sampleRateHz: 24_000)), []
        )

        let stopped = service.stop()
        XCTAssertTrue(stopped.stopped)
        XCTAssertEqual(stopped.snapshot.state, .idle)
        XCTAssertEqual(stopped.partialSamplesFlushed, 0)

        let restarted = try service.start()
        XCTAssertEqual(restarted.state, .running)
        XCTAssertEqual(restarted.interruptions, 0)
        XCTAssertEqual(harness.captureBackend.startCalls.count, 2)
    }

    func testCoordinateBackendStartFailureIsMapped() {
        let harness = makeAudioHarness(permission: .granted)
        harness.captureBackend.startError = AudioError.failed("no audio input device is available")
        XCTAssertThrowsError(try harness.service.capture.start()) { error in
            XCTAssertEqual(
                error as? AudioError,
                .failed("no audio input device is available")
            )
        }
        let snapshot = harness.service.capture.snapshot()
        XCTAssertEqual(snapshot.state, .failed)
        XCTAssertEqual(snapshot.lastError, "no audio input device is available")
    }

    func testPermissionRequestPreflightSyncPromptAndTimeout() throws {
        let granted = makeAudioHarness(permission: .granted)
        let already = try granted.service.requestMicrophonePermission(timeoutMs: 500)
        XCTAssertFalse(already.prompted)
        XCTAssertEqual(already.state, .granted)
        XCTAssertEqual(granted.permission.requestCalls, 0)

        let undetermined = makeAudioHarness(permission: .undetermined)
        undetermined.permission.requestResult = true
        let prompted = try undetermined.service.requestMicrophonePermission(timeoutMs: 500)
        XCTAssertTrue(prompted.prompted)
        XCTAssertEqual(prompted.state, .granted)
        XCTAssertEqual(undetermined.permission.requestCalls, 1)

        let denied = makeAudioHarness(permission: .undetermined)
        denied.permission.requestResult = false
        let refused = try denied.service.requestMicrophonePermission(timeoutMs: 500)
        XCTAssertTrue(refused.prompted)
        XCTAssertEqual(refused.state, .denied)

        let hanging = makeAudioHarness(permission: .undetermined)
        hanging.permission.autoResolveRequest = false
        XCTAssertThrowsError(try hanging.service.requestMicrophonePermission(timeoutMs: 30)) { error in
            guard let audio = error as? AudioError, case .timeout = audio else {
                return XCTFail("expected timeout, got \(error)")
            }
        }
        XCTAssertEqual(hanging.permission.requestCalls, 1)
    }
}
