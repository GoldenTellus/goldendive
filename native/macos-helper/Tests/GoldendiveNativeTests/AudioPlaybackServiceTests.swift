import XCTest
@testable import GoldendiveNativeCore

final class AudioPlaybackServiceTests: XCTestCase {
    private func tone(_ count: Int, value: Int16 = 1_000) -> [Int16] {
        Array(repeating: value, count: count)
    }

    func testPlaySchedulesFramesAndCompletesWithAudioEnd() throws {
        let harness = makeAudioHarness()
        let playback = harness.service.playback
        var ends: [AudioPlaybackEnd] = []
        playback.onAudioEnd = { ends.append($0) }

        let result = try playback.play(samples: tone(960), sampleRateHz: 24_000)
        XCTAssertEqual(result.playID, "play-0")
        XCTAssertEqual(result.audioEndID, "audioend-0")
        XCTAssertEqual(result.frames, 2)
        XCTAssertEqual(result.samples, 960)
        XCTAssertEqual(result.bytes, 1_920)
        XCTAssertEqual(result.durationMs, 40)
        XCTAssertEqual(result.sampleRateHz, 24_000)
        XCTAssertEqual(result.frameMs, 20)
        XCTAssertEqual(result.queuedFrames, 2)
        XCTAssertEqual(result.queuedSamples, 960)
        XCTAssertEqual(result.queuedBytes, 1_920)
        XCTAssertEqual(result.state, .playing)

        XCTAssertEqual(harness.playbackBackend.startCalls.map(\.sampleRateHz), [24_000])
        XCTAssertEqual(harness.playbackBackend.playCalls, 1)
        let enqueued = harness.playbackBackend.enqueued
        XCTAssertEqual(enqueued.count, 2)
        XCTAssertEqual(enqueued[0].frame.seq, 0)
        XCTAssertEqual(enqueued[0].frame.timestampMs, 0)
        XCTAssertEqual(enqueued[0].frame.samples.count, 480)
        XCTAssertEqual(enqueued[0].frame.sampleRateHz, 24_000)
        XCTAssertEqual(enqueued[0].token, 1)
        XCTAssertEqual(enqueued[1].frame.seq, 1)
        XCTAssertEqual(enqueued[1].frame.timestampMs, 20)
        XCTAssertEqual(enqueued[1].frame.samples.count, 480)

        harness.playbackBackend.complete(seq: 0)
        let mid = playback.snapshot()
        XCTAssertEqual(mid.state, .playing)
        XCTAssertEqual(mid.queuedFrames, 1)
        XCTAssertEqual(mid.framesPlayed, 1)
        XCTAssertTrue(ends.isEmpty)

        // Wrong token / unknown seq events are ignored.
        harness.playbackBackend.complete(seq: 1, token: 999)
        XCTAssertEqual(playback.currentState, .playing)
        harness.playbackBackend.complete(seq: 99)
        XCTAssertEqual(playback.currentState, .playing)

        harness.playbackBackend.complete(seq: 1)
        XCTAssertEqual(playback.currentState, .idle)
        XCTAssertEqual(ends.count, 1)
        XCTAssertEqual(ends[0].playID, "play-0")
        XCTAssertEqual(ends[0].audioEndID, "audioend-0")
        XCTAssertEqual(ends[0].reason, .completed)
        XCTAssertFalse(ends[0].cancelled)
        XCTAssertEqual(ends[0].frames, 2)
        XCTAssertEqual(ends[0].samples, 960)
        let final = playback.snapshot()
        XCTAssertEqual(final.queuedFrames, 0)
        XCTAssertEqual(final.playsCompleted, 1)
        XCTAssertEqual(final.framesPlayed, 2)
        XCTAssertEqual(final.lastEnd, ends[0])
        XCTAssertNil(final.playID)
        XCTAssertNil(final.audioEndID)
    }

    func testAppendToActiveStreamAndRateMismatch() throws {
        let harness = makeAudioHarness()
        let playback = harness.service.playback
        _ = try playback.play(samples: tone(480), sampleRateHz: 24_000)
        let appended = try playback.play(samples: tone(240), sampleRateHz: 24_000)
        XCTAssertEqual(appended.playID, "play-0")
        XCTAssertEqual(appended.audioEndID, "audioend-0")
        XCTAssertEqual(appended.frames, 1)
        XCTAssertEqual(appended.queuedFrames, 2)
        XCTAssertEqual(appended.queuedSamples, 720)
        XCTAssertEqual(harness.playbackBackend.startCalls.count, 1)
        XCTAssertEqual(harness.playbackBackend.playCalls, 2)
        XCTAssertEqual(harness.playbackBackend.enqueued.count, 2)
        XCTAssertEqual(harness.playbackBackend.enqueued[1].frame.seq, 1)
        XCTAssertEqual(harness.playbackBackend.enqueued[1].frame.timestampMs, 20)
        XCTAssertEqual(harness.playbackBackend.enqueued[1].frame.samples.count, 240)

        XCTAssertThrowsError(try playback.play(samples: tone(480), sampleRateHz: 48_000)) { error in
            guard let audio = error as? AudioError, case .busy = audio else {
                return XCTFail("expected busy, got \(error)")
            }
        }
        XCTAssertEqual(playback.currentState, .playing)
        XCTAssertEqual(harness.playbackBackend.enqueued.count, 2)

        harness.playbackBackend.completeAll()
        XCTAssertEqual(playback.currentState, .idle)
        let end = playback.snapshot().lastEnd
        XCTAssertEqual(end?.frames, 2)
        XCTAssertEqual(end?.samples, 720)
        XCTAssertEqual(end?.reason, .completed)
    }

    func testQueueCapacityRejectsAtomically() throws {
        let harness = makeAudioHarness(
            playbackConfig: AudioPlaybackConfig(maxQueueFrames: 2, maxBufferedSamples: 10_000)
        )
        let playback = harness.service.playback
        XCTAssertThrowsError(try playback.play(samples: tone(1_440), sampleRateHz: 24_000)) { error in
            guard let audio = error as? AudioError, case .busy = audio else {
                return XCTFail("expected busy, got \(error)")
            }
        }
        XCTAssertEqual(playback.currentState, .idle)
        XCTAssertEqual(harness.playbackBackend.startCalls.count, 0)
        XCTAssertEqual(harness.playbackBackend.enqueued.count, 0)

        let sampleLimited = makeAudioHarness(
            playbackConfig: AudioPlaybackConfig(maxQueueFrames: 100, maxBufferedSamples: 1_000)
        )
        let limited = sampleLimited.service.playback
        _ = try limited.play(samples: tone(1_000), sampleRateHz: 24_000)
        XCTAssertThrowsError(try limited.play(samples: tone(1), sampleRateHz: 24_000)) { error in
            guard let audio = error as? AudioError, case .busy = audio else {
                return XCTFail("expected busy, got \(error)")
            }
        }
        XCTAssertEqual(limited.snapshot().queuedSamples, 1_000)
    }

    func testStopFlushesAndBargeInCancels() throws {
        let harness = makeAudioHarness()
        let playback = harness.service.playback
        var ends: [AudioPlaybackEnd] = []
        playback.onAudioEnd = { ends.append($0) }
        _ = try playback.play(samples: tone(960), sampleRateHz: 24_000)

        let stopped = playback.stop()
        XCTAssertTrue(stopped.stopped)
        XCTAssertEqual(stopped.playID, "play-0")
        XCTAssertEqual(stopped.audioEndID, "audioend-0")
        XCTAssertEqual(stopped.reason, .stopped)
        XCTAssertEqual(stopped.flushedFrames, 2)
        XCTAssertEqual(stopped.flushedSamples, 960)
        XCTAssertEqual(stopped.state, .idle)
        XCTAssertEqual(harness.playbackBackend.stopCalls, 1)
        XCTAssertEqual(ends.count, 1)
        XCTAssertTrue(ends[0].cancelled)
        XCTAssertEqual(ends[0].reason, .stopped)
        XCTAssertEqual(ends[0].frames, 2)

        // Stale completions after stop are ignored.
        harness.playbackBackend.complete(seq: 0)
        XCTAssertEqual(ends.count, 1)
        XCTAssertEqual(playback.currentState, .idle)
        XCTAssertFalse(playback.stop().stopped)

        _ = try playback.play(samples: tone(480), sampleRateHz: 24_000)
        let barge = playback.stop(reason: .bargeIn)
        XCTAssertTrue(barge.stopped)
        XCTAssertEqual(barge.reason, .bargeIn)
        XCTAssertEqual(ends.last?.reason, .bargeIn)
        XCTAssertTrue(ends.last?.cancelled ?? false)
        XCTAssertEqual(ends.last?.playID, "play-1")
        XCTAssertEqual(ends.last?.audioEndID, "audioend-1")
    }

    func testMuteFlushesAndBlocksNewPlayback() throws {
        let harness = makeAudioHarness()
        let playback = harness.service.playback
        var ends: [AudioPlaybackEnd] = []
        playback.onAudioEnd = { ends.append($0) }
        _ = try playback.play(samples: tone(480), sampleRateHz: 24_000)

        playback.setVolume(0.25)
        XCTAssertEqual(harness.playbackBackend.volumes.last, 0.25)

        let muted = playback.setMuted(true)
        XCTAssertTrue(muted.muted)
        XCTAssertTrue(muted.changed)
        XCTAssertTrue(muted.stopped)
        XCTAssertEqual(muted.playID, "play-0")
        XCTAssertEqual(muted.flushedFrames, 1)
        XCTAssertEqual(muted.flushedSamples, 480)
        XCTAssertEqual(muted.state, .idle)
        XCTAssertEqual(ends.last?.reason, .mute)
        XCTAssertTrue(ends.last?.cancelled ?? false)
        XCTAssertEqual(harness.playbackBackend.volumes.last, 0)
        XCTAssertEqual(harness.playbackBackend.stopCalls, 1)

        XCTAssertThrowsError(try playback.play(samples: tone(480), sampleRateHz: 24_000)) { error in
            guard let audio = error as? AudioError, case .denied = audio else {
                return XCTFail("expected denied, got \(error)")
            }
        }
        let again = playback.setMuted(true)
        XCTAssertFalse(again.changed)
        XCTAssertEqual(playback.snapshot().muted, true)

        let unmuted = playback.setMuted(false)
        XCTAssertTrue(unmuted.muted == false)
        XCTAssertTrue(unmuted.changed)
        XCTAssertFalse(unmuted.stopped)
        XCTAssertEqual(harness.playbackBackend.volumes.last, 0.25)
        let resumed = try playback.play(samples: tone(480), sampleRateHz: 24_000)
        XCTAssertEqual(resumed.state, .playing)
    }

    func testBackendEnqueueAndPlayFailuresFailClosedAndRecover() throws {
        let harness = makeAudioHarness()
        let playback = harness.service.playback
        var ends: [AudioPlaybackEnd] = []
        var errors: [AudioError] = []
        playback.onAudioEnd = { ends.append($0) }
        playback.onError = { errors.append($0) }

        harness.playbackBackend.startError = AudioError.failed("output device missing")
        XCTAssertThrowsError(try playback.play(samples: tone(480), sampleRateHz: 24_000)) { error in
            XCTAssertEqual(error as? AudioError, .failed("output device missing"))
        }
        XCTAssertEqual(playback.currentState, .failed)
        XCTAssertEqual(playback.snapshot().lastError, "output device missing")
        XCTAssertEqual(errors.count, 1)

        harness.playbackBackend.startError = nil
        _ = try playback.play(samples: tone(960), sampleRateHz: 24_000)
        XCTAssertEqual(playback.currentState, .playing)

        // Mid-batch enqueue failure flushes already scheduled frames and reports failure.
        let partial = makeAudioHarness()
        let partialPlayback = partial.service.playback
        var partialEnds: [AudioPlaybackEnd] = []
        partialPlayback.onAudioEnd = { partialEnds.append($0) }
        partial.playbackBackend.enqueueErrorAfter = 1
        XCTAssertThrowsError(try partialPlayback.play(samples: tone(960), sampleRateHz: 24_000)) { error in
            guard let audio = error as? AudioError, case .failed = audio else {
                return XCTFail("expected failed, got \(error)")
            }
        }
        XCTAssertEqual(partialPlayback.currentState, .failed)
        XCTAssertEqual(partial.playbackBackend.stopCalls, 1)
        XCTAssertEqual(partialEnds.count, 1)
        XCTAssertTrue(partialEnds[0].cancelled)
        XCTAssertEqual(partialEnds[0].reason, .failed)
        XCTAssertEqual(partialPlayback.snapshot().queuedFrames, 0)

        // Failure on the very first frame emits no end callback (nothing was scheduled).
        let firstFrame = makeAudioHarness()
        var firstEnds: [AudioPlaybackEnd] = []
        firstFrame.service.playback.onAudioEnd = { firstEnds.append($0) }
        firstFrame.playbackBackend.enqueueErrorAfter = 0
        XCTAssertThrowsError(try firstFrame.service.playback.play(samples: tone(480), sampleRateHz: 24_000))
        XCTAssertEqual(firstFrame.service.playback.currentState, .failed)
        XCTAssertTrue(firstEnds.isEmpty)

        // play() failure after scheduling emits a failed end.
        let playFail = makeAudioHarness()
        var playEnds: [AudioPlaybackEnd] = []
        playFail.service.playback.onAudioEnd = { playEnds.append($0) }
        playFail.playbackBackend.playError = AudioError.failed("cannot start player")
        XCTAssertThrowsError(try playFail.service.playback.play(samples: tone(960), sampleRateHz: 24_000))
        XCTAssertEqual(playFail.service.playback.currentState, .failed)
        XCTAssertEqual(playEnds.count, 1)
        XCTAssertEqual(playEnds[0].reason, .failed)
        XCTAssertTrue(playEnds[0].cancelled)
        XCTAssertEqual(playFail.playbackBackend.stopCalls, 1)

        // Backend interrupted/failed events flush active streams.
        harness.playbackBackend.emitInterrupted()
        XCTAssertEqual(playback.currentState, .idle)
        XCTAssertEqual(ends.last?.reason, .interrupted)
        XCTAssertTrue(ends.last?.cancelled ?? false)
        XCTAssertEqual(harness.playbackBackend.stopCalls, 1)

        _ = try playback.play(samples: tone(480), sampleRateHz: 24_000)
        harness.playbackBackend.emitFailed("speaker went away")
        XCTAssertEqual(playback.currentState, .failed)
        XCTAssertEqual(playback.snapshot().lastError, "audio playback failed: speaker went away")
        XCTAssertEqual(ends.last?.reason, .failed)
        XCTAssertTrue(ends.last?.cancelled ?? false)
        XCTAssertEqual(errors.last?.helperError().code, "failed")

        // Explicit stop clears the failed state so a later stream can start.
        XCTAssertFalse(playback.stop().stopped)
        XCTAssertEqual(playback.currentState, .idle)
        let recovered = try playback.play(samples: tone(480), sampleRateHz: 24_000)
        XCTAssertEqual(recovered.state, .playing)
    }

    func testResetClearsTransientState() throws {
        let harness = makeAudioHarness()
        let playback = harness.service.playback
        var ends: [AudioPlaybackEnd] = []
        playback.onAudioEnd = { ends.append($0) }
        _ = try playback.play(samples: tone(480), sampleRateHz: 24_000)
        playback.setVolume(0.5)
        playback.reset()
        XCTAssertEqual(ends.count, 1)
        XCTAssertEqual(ends[0].reason, .stopped)
        XCTAssertTrue(ends[0].cancelled)
        let snapshot = playback.snapshot()
        XCTAssertEqual(snapshot.state, .idle)
        XCTAssertEqual(snapshot.queuedFrames, 0)
        XCTAssertEqual(snapshot.framesPlayed, 0)
        XCTAssertEqual(snapshot.playsCompleted, 0)
        XCTAssertEqual(snapshot.playsCancelled, 0)
        XCTAssertNil(snapshot.lastEnd)
        XCTAssertNil(snapshot.lastError)
        XCTAssertFalse(snapshot.muted)
        XCTAssertEqual(snapshot.volume, 1.0)
        XCTAssertEqual(harness.playbackBackend.volumes.last, 1.0)
        playback.reset()
        XCTAssertEqual(playback.currentState, .idle)
    }
}
