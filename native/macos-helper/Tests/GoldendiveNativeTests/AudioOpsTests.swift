import XCTest
@testable import GoldendiveNativeCore

final class AudioOpsTests: XCTestCase {
    private func send(_ session: inout HelperSession, _ line: String) -> [String: Any] {
        guard let reply = outcomeReply(handleLine(&session, line)) else {
            XCTFail("expected reply for \(line.prefix(80))")
            return [:]
        }
        return jsonObject(reply)
    }

    private func sendOutcome(_ session: inout HelperSession, _ line: String) -> SessionOutcome? {
        handleLine(&session, line)
    }

    private let allAudioOps = [
        "audio.status", "audio.capture.start", "audio.capture.stop",
        "audio.capture.cancel", "audio.capture.read", "audio.play", "audio.stop",
        "audio.mute", "audio.barge_in", "audio.permission.request",
        "tts.speak", "tts.stop", "tts.voices"
    ]

    func testAllAudioOpsDispatch() {
        let lines: [(String, String)] = [
            ("audio.status", "{}"),
            ("audio.capture.start", "{}"),
            ("audio.capture.stop", "{}"),
            ("audio.capture.cancel", "{}"),
            ("audio.capture.read", "{}"),
            ("audio.play", #"{"pcm":"\#(pcmBase64([0, 1]))"}"#),
            ("audio.stop", "{}"),
            ("audio.mute", #"{"muted":true}"#),
            ("audio.barge_in", "{}"),
            ("audio.permission.request", "{}"),
            ("tts.speak", #"{"text":"hello"}"#),
            ("tts.stop", "{}"),
            ("tts.voices", "{}")
        ]
        for (index, entry) in lines.enumerated() {
            let harness = makeAudioHarness(permission: .granted)
            var session = audioTestSession(harness)
            let body = entry.1 == "{}" ? "" : String(entry.1.dropFirst().dropLast())
            let line = "{\"id\":\(index + 1),\"op\":\"\(entry.0)\"\(body.isEmpty ? "" : "," + body)}"
            let object = send(&session, line)
            XCTAssertEqual(object["code"] as? String, nil, "\(entry.0): \(object)")
            XCTAssertTrue(isJSONBool(object["ok"], true), "\(entry.0): \(object)")
            XCTAssertEqual(numberInt(object["id"]), index + 1, entry.0)
        }
        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        let unknown = send(&session, #"{"id":50,"op":"audio.bogus"}"#)
        XCTAssertEqual(unknown["code"] as? String, "unsupported")
        XCTAssertEqual(unknown["error"] as? String, "unsupported: unknown op 'audio.bogus'")
    }

    func testEveryAudioOpRequiresAuthAndNeverTouchesBackends() {
        let lines: [(String, String)] = [
            ("audio.status", #"{"id":%d,"op":"audio.status"}"#),
            ("audio.capture.start", #"{"id":%d,"op":"audio.capture.start"}"#),
            ("audio.capture.stop", #"{"id":%d,"op":"audio.capture.stop"}"#),
            ("audio.capture.cancel", #"{"id":%d,"op":"audio.capture.cancel"}"#),
            ("audio.capture.read", #"{"id":%d,"op":"audio.capture.read"}"#),
            ("audio.play", #"{"id":%d,"op":"audio.play","pcm":"\#(pcmBase64([1, 2, 3]))"}"#),
            ("audio.stop", #"{"id":%d,"op":"audio.stop"}"#),
            ("audio.mute", #"{"id":%d,"op":"audio.mute","muted":true}"#),
            ("audio.barge_in", #"{"id":%d,"op":"audio.barge_in"}"#),
            ("audio.permission.request", #"{"id":%d,"op":"audio.permission.request"}"#),
            ("tts.speak", #"{"id":%d,"op":"tts.speak","text":"top-secret utterance"}"#),
            ("tts.stop", #"{"id":%d,"op":"tts.stop"}"#),
            ("tts.voices", #"{"id":%d,"op":"tts.voices"}"#)
        ]
        for (index, entry) in lines.enumerated() {
            let harness = makeAudioHarness(permission: .granted)
            var session = audioTestSession(harness, token: "audio-token-77")
            let line = String(format: entry.1, index + 1)
            let object = send(&session, line)
            XCTAssertEqual(object["code"] as? String, "auth_failed", entry.0)
            XCTAssertTrue(isJSONBool(object["ok"], false), entry.0)
            XCTAssertTrue(
                (object["error"] as? String ?? "").hasPrefix("auth_failed:"), entry.0
            )
            XCTAssertEqual(numberInt(object["id"]), index + 1, entry.0)
            XCTAssertFalse(
                String(describing: object).contains("audio-token-77"), entry.0
            )
            XCTAssertFalse(
                String(describing: object).contains("top-secret utterance"), entry.0
            )
            XCTAssertEqual(harness.permission.preflightCalls, 0, entry.0)
            XCTAssertEqual(harness.permission.requestCalls, 0, entry.0)
            XCTAssertTrue(harness.captureBackend.startCalls.isEmpty, entry.0)
            XCTAssertTrue(harness.playbackBackend.startCalls.isEmpty, entry.0)
            XCTAssertTrue(harness.speechBackend.speakCalls.isEmpty, entry.0)

            // Wrong token fails too; correct token succeeds.
            let wrong = send(&session, String(
                format: entry.1.replacingOccurrences(of: "\"op\"", with: "\"auth\":\"nope\",\"op\""),
                index + 1
            ))
            XCTAssertEqual(wrong["code"] as? String, "auth_failed", entry.0)
        }
    }

    func testAudioStatusShapeAndPermissions() {
        let harness = makeAudioHarness(permission: .denied)
        var session = audioTestSession(harness)
        let status = send(&session, #"{"id":1,"op":"audio.status"}"#)
        XCTAssertTrue(isJSONBool(status["ok"], true))
        XCTAssertEqual(status["source"] as? String, "AVFoundation")
        XCTAssertTrue(isJSONBool(status["muted"], false))
        let permissions = status["permissions"] as? [String: Any]
        XCTAssertEqual(permissions?["microphone"] as? String, "denied")
        XCTAssertTrue(isJSONBool(permissions?["granted"], false))
        let format = status["format"] as? [String: Any]
        XCTAssertEqual(numberInt(format?["sample_rate"]), 24_000)
        XCTAssertEqual(numberInt(format?["channels"]), 1)
        XCTAssertEqual(numberInt(format?["bits"]), 16)
        XCTAssertEqual(numberInt(format?["frame_ms"]), 20)
        XCTAssertEqual(numberInt(format?["frame_samples"]), 480)

        let capture = status["capture"] as? [String: Any]
        XCTAssertEqual(capture?["state"] as? String, "idle")
        XCTAssertTrue(isJSONBool(capture?["active"], false))
        XCTAssertEqual(numberInt(capture?["queued_frames"]), 0)
        XCTAssertTrue(capture?["last_error"] is NSNull)

        let playback = status["playback"] as? [String: Any]
        XCTAssertEqual(playback?["state"] as? String, "idle")
        XCTAssertTrue(isJSONBool(playback?["muted"], false))
        XCTAssertEqual(numberInt(playback?["queued_frames"]), 0)
        XCTAssertTrue(playback?["last_end"] is NSNull)

        let speech = status["speech"] as? [String: Any]
        XCTAssertTrue(isJSONBool(speech?["speaking"], false))
        XCTAssertEqual(numberInt(speech?["voice_count"]), 4)
        XCTAssertTrue(isJSONBool(speech?["speech_fallback"], true))
        XCTAssertTrue(speech?["last_event"] is NSNull)
        XCTAssertEqual(harness.permission.requestCalls, 0, "status must only preflight")
        XCTAssertGreaterThanOrEqual(harness.permission.preflightCalls, 1)

        // Status reflects active capture/playback/speech state.
        let active = makeAudioHarness(permission: .granted)
        var activeSession = audioTestSession(active)
        _ = send(&activeSession, #"{"id":2,"op":"audio.capture.start"}"#)
        _ = send(&activeSession, #"{"id":3,"op":"audio.play","pcm":"\#(pcmBase64(Array(repeating: 0, count: 480)))"}"#)
        _ = send(&activeSession, #"{"id":4,"op":"tts.speak","text":"hello"}"#)
        let activeStatus = send(&activeSession, #"{"id":5,"op":"audio.status"}"#)
        let activeCapture = activeStatus["capture"] as? [String: Any]
        XCTAssertEqual(activeCapture?["state"] as? String, "running")
        XCTAssertTrue(isJSONBool(activeCapture?["active"], true))
        let activePlayback = activeStatus["playback"] as? [String: Any]
        XCTAssertEqual(activePlayback?["state"] as? String, "playing")
        XCTAssertEqual(numberInt(activePlayback?["queued_frames"]), 1)
        XCTAssertEqual(activePlayback?["play_id"] as? String, "play-0")
        let activeSpeech = activeStatus["speech"] as? [String: Any]
        XCTAssertTrue(isJSONBool(activeSpeech?["speaking"], true))
        XCTAssertEqual(activeSpeech?["current_utterance_id"] as? String, "speech-0")
    }

    func testCaptureStartValidationAndPermissionFailClosed() {
        let denied = makeAudioHarness(permission: .denied)
        var deniedSession = audioTestSession(denied)
        let deniedReply = send(&deniedSession, #"{"id":1,"op":"audio.capture.start"}"#)
        XCTAssertEqual(deniedReply["code"] as? String, "permission")
        XCTAssertTrue((deniedReply["error"] as? String ?? "").hasPrefix("permission:"))
        XCTAssertTrue(denied.captureBackend.startCalls.isEmpty)
        XCTAssertEqual(denied.permission.requestCalls, 0)

        let undetermined = makeAudioHarness(permission: .undetermined)
        var undeterminedSession = audioTestSession(undetermined)
        let undeterminedReply = send(&undeterminedSession, #"{"id":2,"op":"audio.capture.start"}"#)
        XCTAssertEqual(undeterminedReply["code"] as? String, "permission")
        XCTAssertTrue(
            (undeterminedReply["error"] as? String ?? "").contains("audio.permission.request")
        )
        XCTAssertEqual(undetermined.permission.requestCalls, 0)

        let locked = makeAudioHarness(
            permission: .granted, session: SessionStatus(block: .locked)
        )
        var lockedSession = audioTestSession(locked)
        let lockedReply = send(&lockedSession, #"{"id":3,"op":"audio.capture.start"}"#)
        XCTAssertEqual(lockedReply["code"] as? String, "screen_locked")
        XCTAssertTrue(locked.captureBackend.startCalls.isEmpty)

        let invalidLines: [(String, String)] = [
            (#"{"id":10,"op":"audio.capture.start","sample_rate":true}"#, "sample_rate"),
            (#"{"id":10,"op":"audio.capture.start","sample_rate":7999}"#, "sample_rate"),
            (#"{"id":10,"op":"audio.capture.start","sample_rate_hz":192001}"#, "sample_rate_hz"),
            (#"{"id":10,"op":"audio.capture.start","sample_rate":24000,"sample_rate_hz":16000}"#, "conflicting"),
            (#"{"id":10,"op":"audio.capture.start","frame_ms":0}"#, "frame_ms"),
            (#"{"id":10,"op":"audio.capture.start","frame_ms":1001}"#, "frame_ms"),
            (#"{"id":10,"op":"audio.capture.start","frame_ms":"20"}"#, "frame_ms"),
            (#"{"id":10,"op":"audio.capture.start","max_queue_frames":0}"#, "max_queue_frames"),
            (#"{"id":10,"op":"audio.capture.start","max_queue_frames":4097}"#, "max_queue_frames"),
            (#"{"id":10,"op":"audio.capture.start","sample_rate":192000,"frame_ms":600}"#, "exceeds max 96000")
        ]
        for (line, needle) in invalidLines {
            let harness = makeAudioHarness(permission: .granted)
            var session = audioTestSession(harness)
            let reply = send(&session, line)
            XCTAssertEqual(reply["code"] as? String, "invalid_args", "\(needle): \(reply)")
            XCTAssertTrue(
                (reply["error"] as? String ?? "").contains(needle), "\(needle): \(reply)"
            )
            XCTAssertEqual(Set(reply.keys), ["id", "ok", "code", "error"])
            XCTAssertTrue(harness.captureBackend.startCalls.isEmpty)
        }

        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        let ok = send(
            &session,
            #"{"id":20,"op":"audio.capture.start","sample_rate":16000,"frame_ms":10,"max_queue_frames":8}"#
        )
        XCTAssertTrue(isJSONBool(ok["ok"], true), "\(ok)")
        XCTAssertTrue(isJSONBool(ok["capture"], true))
        XCTAssertEqual(ok["state"] as? String, "running")
        XCTAssertTrue(isJSONBool(ok["active"], true))
        XCTAssertEqual(numberInt(ok["sample_rate"]), 16_000)
        XCTAssertEqual(numberInt(ok["frame_ms"]), 10)
        XCTAssertEqual(numberInt(ok["frame_samples"]), 160)
        XCTAssertEqual(numberInt(ok["max_queue_frames"]), 8)
        XCTAssertEqual(ok["permission"] as? String, "granted")
        XCTAssertEqual(harness.captureBackend.startCalls.map(\.sampleRateHz), [16_000])
        let second = send(&session, #"{"id":21,"op":"audio.capture.start"}"#)
        XCTAssertEqual(second["code"] as? String, "busy")
    }

    func testCaptureReadStopCancelFlow() {
        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        _ = send(&session, #"{"id":1,"op":"audio.capture.start"}"#)
        harness.captureBackend.emit(CapturedInputBuffer(
            channels: [Array(repeating: Float(0.5), count: 960)], sampleRateHz: 24_000
        ))
        harness.captureBackend.emit(CapturedInputBuffer(
            channels: [Array(repeating: Float(0.25), count: 240)], sampleRateHz: 24_000
        ))

        let first = send(&session, #"{"id":2,"op":"audio.capture.read","max_frames":1}"#)
        XCTAssertTrue(isJSONBool(first["ok"], true), "\(first)")
        XCTAssertEqual(numberInt(first["frame_count"]), 1)
        XCTAssertEqual(numberInt(first["sample_count"]), 480)
        XCTAssertEqual(numberInt(first["byte_count"]), 960)
        XCTAssertEqual(numberInt(first["remaining_frames"]), 1)
        let frames = first["frames"] as? [[String: Any]]
        XCTAssertEqual(frames?.count, 1)
        XCTAssertEqual(numberInt(frames?[0]["seq"]), 0)
        XCTAssertEqual(numberInt(frames?[0]["timestamp_ms"]), 0)
        XCTAssertEqual(numberInt(frames?[0]["samples"]), 480)
        XCTAssertEqual(numberInt(frames?[0]["bytes"]), 960)
        XCTAssertEqual(frames?[0]["rms"] as? Double ?? 0, 0.5, accuracy: 0.001)
        XCTAssertEqual(decodeBase64(frames?[0]["pcm"]), Array(repeating: 16_384, count: 480))

        let tooSmall = send(&session, #"{"id":3,"op":"audio.capture.read","max_bytes":500}"#)
        XCTAssertEqual(numberInt(tooSmall["frame_count"]), 0)
        XCTAssertEqual(numberInt(tooSmall["remaining_frames"]), 1)

        let second = send(&session, #"{"id":4,"op":"audio.capture.read"}"#)
        XCTAssertEqual(numberInt(second["frame_count"]), 1)
        XCTAssertEqual(numberInt(second["remaining_frames"]), 0)
        let secondFrame = (second["frames"] as? [[String: Any]])?.first
        XCTAssertEqual(numberInt(secondFrame?["seq"]), 1)
        XCTAssertEqual(numberInt(secondFrame?["timestamp_ms"]), 20)
        XCTAssertEqual(decodeBase64(secondFrame?["pcm"]), Array(repeating: 16_384, count: 480))

        let stopped = send(&session, #"{"id":5,"op":"audio.capture.stop"}"#)
        XCTAssertTrue(isJSONBool(stopped["stopped"], true))
        XCTAssertEqual(numberInt(stopped["partial_samples_flushed"]), 240)
        XCTAssertEqual(stopped["state"] as? String, "idle")
        XCTAssertFalse(isJSONBool(stopped["active"], true))
        XCTAssertEqual(numberInt(stopped["frames_captured"]), 3)
        XCTAssertEqual(numberInt(stopped["samples_captured"]), 1_200)
        XCTAssertEqual(harness.captureBackend.stopCalls, 1)

        let tail = send(&session, #"{"id":6,"op":"audio.capture.read"}"#)
        XCTAssertEqual(numberInt(tail["frame_count"]), 1)
        let tailFrame = (tail["frames"] as? [[String: Any]])?.first
        XCTAssertEqual(numberInt(tailFrame?["seq"]), 2)
        XCTAssertEqual(numberInt(tailFrame?["samples"]), 240)
        XCTAssertEqual(decodeBase64(tailFrame?["pcm"]), Array(repeating: 8_192, count: 240))

        // Cancel while active discards queued frames and the partial tail.
        _ = send(&session, #"{"id":7,"op":"audio.capture.start"}"#)
        harness.captureBackend.emit(CapturedInputBuffer(
            channels: [Array(repeating: Float(0.5), count: 960 + 100)], sampleRateHz: 24_000
        ))
        let cancelled = send(&session, #"{"id":8,"op":"audio.capture.cancel"}"#)
        XCTAssertTrue(isJSONBool(cancelled["cancelled"], true))
        XCTAssertTrue(isJSONBool(cancelled["was_active"], true))
        XCTAssertEqual(numberInt(cancelled["discarded_frames"]), 2)
        XCTAssertEqual(numberInt(cancelled["discarded_samples"]), 960)
        XCTAssertEqual(numberInt(cancelled["discarded_bytes"]), 1_920)
        XCTAssertEqual(numberInt(cancelled["partial_samples_discarded"]), 100)
        XCTAssertEqual(harness.captureBackend.stopCalls, 2)
        let empty = send(&session, #"{"id":9,"op":"audio.capture.read"}"#)
        XCTAssertEqual(numberInt(empty["frame_count"]), 0)

        for line in [
            #"{"id":10,"op":"audio.capture.read","max_frames":0}"#,
            #"{"id":11,"op":"audio.capture.read","max_bytes":1}"#,
            #"{"id":12,"op":"audio.capture.read","max_bytes":524289}"#,
            #"{"id":13,"op":"audio.capture.read","max_frames":true}"#
        ] {
            let reply = send(&session, line)
            XCTAssertEqual(reply["code"] as? String, "invalid_args", line)
        }
    }

    func testPlayValidationAndSuccess() {
        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        let huge = Data(count: AudioConstants.maxPlayPcmBytes + 2).base64EncodedString()
        let tooLongEncoded = Data(count: AudioConstants.maxPlayPcmBytes + 3).base64EncodedString()
        // 262147 bytes -> 349532 base64 chars > maxEncoded (349528).
        XCTAssertGreaterThan(tooLongEncoded.count, 349_528)
        let odd = Data([1, 2, 3]).base64EncodedString()
        let invalidLines: [(String, String)] = [
            (#"{"id":1,"op":"audio.play"}"#, "pcm is required"),
            (#"{"id":1,"op":"audio.play","pcm":42}"#, "pcm must be a base64 string"),
            (#"{"id":1,"op":"audio.play","pcm":""}"#, "pcm is empty"),
            (#"{"id":1,"op":"audio.play","pcm":"not base64!!"}"#, "not valid base64"),
            (#"{"id":1,"op":"audio.play","pcm":"A"}"#, "not valid base64"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(odd)"}"#, "even byte length"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(huge)"}"#, "262146"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(tooLongEncoded)"}"#, "exceeds"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(pcmBase64([1]))","sample_rate":true}"#, "sample_rate"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(pcmBase64([1]))","sample_rate":7999}"#, "sample_rate"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(pcmBase64([1]))","sample_rate":24000,"sample_rate_hz":16000}"#, "conflicting"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(pcmBase64([1]))","frame_ms":0}"#, "frame_ms"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(pcmBase64([1]))","frame_ms":1001}"#, "frame_ms"),
            (#"{"id":1,"op":"audio.play","pcm":"\#(pcmBase64([1]))","sample_rate":192000,"frame_ms":600}"#, "frame_ms")
        ]
        for (line, needle) in invalidLines {
            let reply = send(&session, line)
            XCTAssertEqual(reply["code"] as? String, "invalid_args", "\(needle): \(reply)")
            XCTAssertTrue(
                (reply["error"] as? String ?? "").contains(needle), "\(needle): \(reply)"
            )
            XCTAssertEqual(Set(reply.keys), ["id", "ok", "code", "error"])
        }
        XCTAssertTrue(harness.playbackBackend.startCalls.isEmpty)

        let samples = Array(repeating: Int16(1_000), count: 480)
        let ok = send(
            &session,
            #"{"id":2,"op":"audio.play","pcm":"\#(pcmBase64(samples))","sample_rate":16000,"frame_ms":20}"#
        )
        XCTAssertTrue(isJSONBool(ok["ok"], true), "\(ok)")
        XCTAssertTrue(isJSONBool(ok["queued"], true))
        XCTAssertEqual(ok["play_id"] as? String, "play-0")
        XCTAssertEqual(ok["audio_end_id"] as? String, "audioend-0")
        XCTAssertEqual(numberInt(ok["frames"]), 2)
        XCTAssertEqual(numberInt(ok["samples"]), 480)
        XCTAssertEqual(numberInt(ok["bytes"]), 960)
        XCTAssertEqual(numberInt(ok["sample_rate"]), 16_000)
        XCTAssertEqual(numberInt(ok["frame_ms"]), 20)
        XCTAssertEqual(numberInt(ok["duration_ms"]), 30)
        XCTAssertEqual(numberInt(ok["queued_frames"]), 2)
        XCTAssertEqual(numberInt(ok["queued_samples"]), 480)
        XCTAssertEqual(numberInt(ok["queued_bytes"]), 960)
        XCTAssertEqual(ok["state"] as? String, "playing")
        XCTAssertEqual(harness.playbackBackend.startCalls.map(\.sampleRateHz), [16_000])
        XCTAssertEqual(harness.playbackBackend.enqueued.count, 2)
        XCTAssertEqual(harness.playbackBackend.enqueued[0].frame.samples, Array(repeating: Int16(1_000), count: 320))
        XCTAssertEqual(harness.playbackBackend.enqueued[0].frame.sampleRateHz, 16_000)
        XCTAssertEqual(harness.playbackBackend.enqueued[0].frame.samples.count, 320)
        XCTAssertEqual(harness.playbackBackend.enqueued[1].frame.samples.count, 160)

        // pcm_base64 alias is accepted.
        let aliasHarness = makeAudioHarness(permission: .granted)
        var aliasSession = audioTestSession(aliasHarness)
        let alias = send(
            &aliasSession,
            #"{"id":3,"op":"audio.play","pcm_base64":"\#(pcmBase64([0, 0]))"}"#
        )
        XCTAssertTrue(isJSONBool(alias["ok"], true), "\(alias)")
        XCTAssertEqual(numberInt(alias["samples"]), 2)

        // Queue overflow fails closed with busy and does not touch the backend.
        let full = makeAudioHarness(
            permission: .granted,
            playbackConfig: AudioPlaybackConfig(maxQueueFrames: 1, maxBufferedSamples: 10_000)
        )
        var fullSession = audioTestSession(full)
        XCTAssertTrue(isJSONBool(
            send(&fullSession, #"{"id":4,"op":"audio.play","pcm":"\#(pcmBase64(Array(repeating: 0, count: 480)))"}"#)["ok"],
            true
        ))
        let busy = send(
            &fullSession,
            #"{"id":5,"op":"audio.play","pcm":"\#(pcmBase64(Array(repeating: 0, count: 480)))"}"#
        )
        XCTAssertEqual(busy["code"] as? String, "busy")
        XCTAssertEqual(full.playbackBackend.enqueued.count, 1)
    }

    func testPlayStopBargeInAndMuteOps() {
        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        _ = send(
            &session,
            #"{"id":1,"op":"audio.play","pcm":"\#(pcmBase64(Array(repeating: 0, count: 960)))"}"#
        )
        let stopped = send(&session, #"{"id":2,"op":"audio.stop"}"#)
        XCTAssertTrue(isJSONBool(stopped["ok"], true), "\(stopped)")
        XCTAssertTrue(isJSONBool(stopped["stopped"], true))
        XCTAssertEqual(stopped["play_id"] as? String, "play-0")
        XCTAssertEqual(stopped["audio_end_id"] as? String, "audioend-0")
        XCTAssertEqual(numberInt(stopped["flushed_frames"]), 2)
        XCTAssertEqual(numberInt(stopped["flushed_samples"]), 960)
        XCTAssertEqual(stopped["reason"] as? String, "stopped")
        XCTAssertEqual(stopped["state"] as? String, "idle")
        XCTAssertTrue(isJSONBool(stopped["speech_stopped"], false))
        XCTAssertTrue(isJSONBool(stopped["speaking"], false))
        let again = send(&session, #"{"id":3,"op":"audio.stop"}"#)
        XCTAssertFalse(isJSONBool(again["stopped"], true))
        XCTAssertTrue(again["play_id"] is NSNull)

        // barge_in flag stops both playback and speech.
        _ = send(
            &session,
            #"{"id":4,"op":"audio.play","pcm":"\#(pcmBase64([1, 2, 3, 4]))"}"#
        )
        _ = send(&session, #"{"id":5,"op":"tts.speak","text":"talking"}"#)
        let bargeStop = send(&session, #"{"id":6,"op":"audio.stop","barge_in":true}"#)
        XCTAssertTrue(isJSONBool(bargeStop["stopped"], true))
        XCTAssertEqual(bargeStop["reason"] as? String, "barge_in")
        XCTAssertTrue(isJSONBool(bargeStop["speech_stopped"], true))
        XCTAssertEqual(bargeStop["speech_utterance_id"] as? String, "speech-0")
        XCTAssertEqual(bargeStop["speech_audio_end_id"] as? String, "system-0")
        XCTAssertTrue(isJSONBool(bargeStop["speaking"], false))
        XCTAssertEqual(harness.speechBackend.stopCalls, [.immediate])

        // Explicit audio.barge_in op.
        _ = send(
            &session,
            #"{"id":7,"op":"audio.play","pcm":"\#(pcmBase64([1, 2]))"}"#
        )
        _ = send(&session, #"{"id":8,"op":"tts.speak","text":"again"}"#)
        let barge = send(&session, #"{"id":9,"op":"audio.barge_in"}"#)
        XCTAssertTrue(isJSONBool(barge["barge_in"], true))
        XCTAssertTrue(isJSONBool(barge["stopped"], true))
        XCTAssertEqual(barge["state"] as? String, "idle")
        XCTAssertTrue(isJSONBool(barge["speech_stopped"], true))
        XCTAssertEqual(barge["speech_reason"] as? String, "barge_in")
        XCTAssertTrue(isJSONBool(barge["speaking"], false))

        // audio.stop validates reason/barge_in types.
        for line in [
            #"{"id":10,"op":"audio.stop","reason":"explode"}"#,
            #"{"id":10,"op":"audio.stop","reason":42}"#,
            #"{"id":10,"op":"audio.stop","barge_in":"yes"}"#
        ] {
            let reply = send(&session, line)
            XCTAssertEqual(reply["code"] as? String, "invalid_args", line)
        }

        // Mute validation, flush semantics and denied operations.
        for line in [
            #"{"id":11,"op":"audio.mute"}"#,
            #"{"id":11,"op":"audio.mute","muted":"yes"}"#,
            #"{"id":11,"op":"audio.mute","muted":1}"#
        ] {
            let reply = send(&session, line)
            XCTAssertEqual(reply["code"] as? String, "invalid_args", line)
        }
        _ = send(
            &session,
            #"{"id":12,"op":"audio.play","pcm":"\#(pcmBase64(Array(repeating: 0, count: 480)))"}"#
        )
        _ = send(&session, #"{"id":13,"op":"tts.speak","text":"muted speech"}"#)
        let mute = send(&session, #"{"id":14,"op":"audio.mute","muted":true}"#)
        XCTAssertTrue(isJSONBool(mute["muted"], true))
        XCTAssertTrue(isJSONBool(mute["changed"], true))
        XCTAssertTrue(isJSONBool(mute["playback_stopped"], true))
        XCTAssertTrue(isJSONBool(mute["speech_stopped"], true))
        XCTAssertTrue(isJSONBool(mute["speaking"], false))
        XCTAssertEqual(mute["speech_utterance_id"] as? String, "speech-2")
        let status = send(&session, #"{"id":15,"op":"audio.status"}"#)
        XCTAssertTrue(isJSONBool(status["muted"], true))
        let deniedPlay = send(
            &session,
            #"{"id":16,"op":"audio.play","pcm":"\#(pcmBase64([1, 2]))"}"#
        )
        XCTAssertEqual(deniedPlay["code"] as? String, "denied")
        let deniedSpeech = send(&session, #"{"id":17,"op":"tts.speak","text":"nope"}"#)
        XCTAssertEqual(deniedSpeech["code"] as? String, "denied")
        XCTAssertEqual(harness.speechBackend.speakCalls.count, 3)
        let muteAgain = send(&session, #"{"id":18,"op":"audio.mute","muted":true}"#)
        XCTAssertFalse(isJSONBool(muteAgain["changed"], true))
        XCTAssertFalse(isJSONBool(muteAgain["playback_stopped"], true))
        let unmute = send(&session, #"{"id":19,"op":"audio.mute","muted":false}"#)
        XCTAssertFalse(isJSONBool(unmute["muted"], true))
        XCTAssertTrue(isJSONBool(unmute["changed"], true))
        XCTAssertTrue(isJSONBool(
            send(&session, #"{"id":20,"op":"tts.speak","text":"ok"}"#)["ok"], true
        ))
    }

    func testTtsSpeakValidationAndSuccess() {
        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        let longText = String(repeating: "x", count: AudioConstants.maxTtsChars + 1)
        let invalidLines: [(String, String)] = [
            (#"{"id":1,"op":"tts.speak"}"#, "text is required"),
            (#"{"id":1,"op":"tts.speak","text":42}"#, "text is required"),
            (#"{"id":1,"op":"tts.speak","text":"   "}"#, "tts text is empty"),
            (#"{"id":1,"op":"tts.speak","text":"\#(longText)"}"#, "2001 chars, max is 2000"),
            (#"{"id":1,"op":"tts.speak","text":"hi","voice":42}"#, "voice must be a string"),
            (#"{"id":1,"op":"tts.speak","text":"hi","voice":""}"#, "voice must be a non-empty string"),
            (#"{"id":1,"op":"tts.speak","text":"hi","voice":"   "}"#, "voice must be a non-empty string"),
            (#"{"id":1,"op":"tts.speak","text":"hi","language":42}"#, "language must be a string"),
            (#"{"id":1,"op":"tts.speak","text":"hi","language":"bad lang!"}"#, "language must be a language code"),
            (#"{"id":1,"op":"tts.speak","text":"hi","rate":"fast"}"#, "rate must be a number"),
            (#"{"id":1,"op":"tts.speak","text":"hi","rate":true}"#, "rate must be a number"),
            (#"{"id":1,"op":"tts.speak","text":"hi","rate":0.1}"#, "rate must be between"),
            (#"{"id":1,"op":"tts.speak","text":"hi","rate":2.1}"#, "rate must be between"),
            (#"{"id":1,"op":"tts.speak","text":"hi","pitch":0.4}"#, "pitch must be between"),
            (#"{"id":1,"op":"tts.speak","text":"hi","pitch":2.1}"#, "pitch must be between"),
            (#"{"id":1,"op":"tts.speak","text":"hi","volume":-0.1}"#, "volume must be between"),
            (#"{"id":1,"op":"tts.speak","text":"hi","volume":1.1}"#, "volume must be between"),
            (#"{"id":1,"op":"tts.speak","text":"hi","volume":true}"#, "volume must be a number"),
            (#"{"id":1,"op":"tts.speak","text":"secret utterance","voice":"NoSuchVoice"}"#, "voice not available"),
            (#"{"id":1,"op":"tts.speak","text":"secret utterance","language":"fr-FR"}"#, "language not available")
        ]
        for (line, needle) in invalidLines {
            let reply = send(&session, line)
            XCTAssertTrue(
                reply["code"] as? String == "invalid_args" || reply["code"] as? String == "unsupported",
                "\(needle): \(reply)"
            )
            XCTAssertTrue(
                (reply["error"] as? String ?? "").contains(needle), "\(needle): \(reply)"
            )
            XCTAssertEqual(Set(reply.keys), ["id", "ok", "code", "error"], needle)
            XCTAssertFalse(String(describing: reply).contains("secret utterance"), needle)
            XCTAssertFalse(String(describing: reply).contains("top-secret"), needle)
        }
        XCTAssertTrue(harness.speechBackend.speakCalls.isEmpty)

        let ok = send(
            &session,
            #"{"id":2,"op":"tts.speak","text":"hidden hello","voice":"Daniel","rate":1.5,"pitch":1.2,"volume":0.6}"#
        )
        XCTAssertTrue(isJSONBool(ok["ok"], true), "\(ok)")
        XCTAssertTrue(isJSONBool(ok["speech_fallback"], true))
        XCTAssertEqual(ok["utterance_id"] as? String, "speech-0")
        XCTAssertEqual(ok["audio_end_id"] as? String, "system-0")
        XCTAssertEqual(ok["voice"] as? String, "com.apple.voice.enhanced.en-GB.Daniel")
        XCTAssertEqual(ok["language"] as? String, "en-GB")
        XCTAssertEqual(ok["rate"] as? Double ?? 0, 0.75, accuracy: 0.0001)
        XCTAssertEqual(ok["rate_multiplier"] as? Double ?? 0, 1.5, accuracy: 0.0001)
        XCTAssertEqual(ok["pitch"] as? Double ?? 0, 1.2, accuracy: 0.0001)
        XCTAssertEqual(ok["volume"] as? Double ?? 0, 0.6, accuracy: 0.0001)
        XCTAssertTrue(isJSONBool(ok["speaking"], true))
        XCTAssertTrue(ok["replaced_utterance_id"] is NSNull)
        XCTAssertTrue(ok["replaced_audio_end_id"] is NSNull)
        XCTAssertFalse(String(describing: ok).contains("hidden hello"))
        let spec = harness.speechBackend.speakCalls[0]
        XCTAssertEqual(spec.text, "hidden hello")
        XCTAssertEqual(spec.voiceIdentifier, "com.apple.voice.enhanced.en-GB.Daniel")
        XCTAssertEqual(spec.rate, 0.75, accuracy: 0.0001)
        XCTAssertEqual(spec.pitch, 1.2, accuracy: 0.0001)
        XCTAssertEqual(spec.volume, 0.6, accuracy: 0.0001)

        let byLanguage = send(&session, #"{"id":3,"op":"tts.speak","text":"こんにちは","language":"ja-JP"}"#)
        XCTAssertTrue(isJSONBool(byLanguage["ok"], true), "\(byLanguage)")
        XCTAssertEqual(byLanguage["voice"] as? String, "com.apple.voice.compact.ja-JP.Kyoko")
        XCTAssertEqual(byLanguage["replaced_utterance_id"] as? String, "speech-0")
        XCTAssertEqual(byLanguage["replaced_audio_end_id"] as? String, "system-0")

        let plain = send(&session, #"{"id":4,"op":"tts.speak","text":"plain"}"#)
        XCTAssertTrue(plain["voice"] is NSNull)
        XCTAssertTrue(plain["language"] is NSNull)
        XCTAssertEqual(plain["utterance_id"] as? String, "speech-2")
        XCTAssertEqual(plain["audio_end_id"] as? String, "system-2")
    }

    func testTtsStopVoicesAndEventStatus() {
        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        _ = send(&session, #"{"id":1,"op":"tts.speak","text":"hello"}"#)
        harness.speechBackend.emit(SpeechEvent(kind: .started, utteranceID: "speech-0"))
        let startedStatus = (send(&session, #"{"id":2,"op":"audio.status"}"#)["speech"] as? [String: Any])
        XCTAssertTrue(isJSONBool(startedStatus?["speaking"], true))
        XCTAssertEqual(startedStatus?["last_event"] as? String, "started")
        XCTAssertEqual(startedStatus?["current_utterance_id"] as? String, "speech-0")

        let stopped = send(&session, #"{"id":3,"op":"tts.stop","reason":"interrupt","boundary":"word"}"#)
        XCTAssertTrue(isJSONBool(stopped["ok"], true), "\(stopped)")
        XCTAssertTrue(isJSONBool(stopped["stopped"], true))
        XCTAssertEqual(stopped["utterance_id"] as? String, "speech-0")
        XCTAssertEqual(stopped["audio_end_id"] as? String, "system-0")
        XCTAssertEqual(stopped["reason"] as? String, "interrupt")
        XCTAssertEqual(stopped["boundary"] as? String, "word")
        XCTAssertFalse(isJSONBool(stopped["speaking"], true))
        XCTAssertTrue(isJSONBool(stopped["speech_fallback"], true))
        XCTAssertEqual(harness.speechBackend.stopCalls, [.word])

        let stoppedStatus = (send(&session, #"{"id":4,"op":"audio.status"}"#)["speech"] as? [String: Any])
        XCTAssertFalse(isJSONBool(stoppedStatus?["speaking"], true))
        XCTAssertEqual(stoppedStatus?["last_event"] as? String, "cancelled")
        XCTAssertEqual(stoppedStatus?["last_stop_reason"] as? String, "interrupt")
        XCTAssertEqual(stoppedStatus?["last_audio_end_id"] as? String, "system-0")
        XCTAssertEqual(numberInt(stoppedStatus?["cancelled"]), 1)

        let idleStop = send(&session, #"{"id":5,"op":"tts.stop"}"#)
        XCTAssertFalse(isJSONBool(idleStop["stopped"], true))
        XCTAssertTrue(idleStop["utterance_id"] is NSNull)

        for line in [
            #"{"id":6,"op":"tts.stop","reason":"explode"}"#,
            #"{"id":6,"op":"tts.stop","reason":42}"#,
            #"{"id":6,"op":"tts.stop","boundary":"paragraph"}"#,
            #"{"id":6,"op":"tts.stop","boundary":false}"#
        ] {
            let reply = send(&session, line)
            XCTAssertEqual(reply["code"] as? String, "invalid_args", line)
        }

        // barge-in alias + finished event updates status.
        _ = send(&session, #"{"id":7,"op":"tts.speak","text":"one"}"#)
        harness.speechBackend.emit(SpeechEvent(kind: .finished, utteranceID: "speech-1"))
        let finished = (send(&session, #"{"id":8,"op":"audio.status"}"#)["speech"] as? [String: Any])
        XCTAssertEqual(finished?["last_event"] as? String, "finished")
        XCTAssertEqual(finished?["last_audio_end_id"] as? String, "system-1")
        XCTAssertEqual(numberInt(finished?["completed"]), 1)
        _ = send(&session, #"{"id":9,"op":"tts.speak","text":"two"}"#)
        let bargeAlias = send(&session, #"{"id":10,"op":"tts.stop","reason":"barge-in"}"#)
        XCTAssertTrue(isJSONBool(bargeAlias["stopped"], true))
        XCTAssertEqual(bargeAlias["reason"] as? String, "barge_in")

        // Voice catalog filtering/limits.
        let all = send(&session, #"{"id":11,"op":"tts.voices"}"#)
        XCTAssertEqual(numberInt(all["count"]), 4)
        XCTAssertEqual(numberInt(all["total"]), 4)
        XCTAssertEqual(numberInt(all["limit"]), 100)
        let rows = all["voices"] as? [[String: Any]]
        XCTAssertEqual(rows?.map { $0["name"] as? String }, ["Daniel", "Samantha", "Kyoko", "Tingting"])
        XCTAssertEqual(rows?.first?["quality"] as? String, "enhanced")
        XCTAssertEqual(rows?.first?["id"] as? String, "com.apple.voice.enhanced.en-GB.Daniel")

        let english = send(&session, #"{"id":12,"op":"tts.voices","language":"en"}"#)
        XCTAssertEqual(numberInt(english["count"]), 2)
        XCTAssertEqual(numberInt(english["total"]), 2)
        let limited = send(&session, #"{"id":13,"op":"tts.voices","language":"en","limit":1}"#)
        XCTAssertEqual(numberInt(limited["count"]), 1)
        XCTAssertEqual(numberInt(limited["total"]), 2)
        let none = send(&session, #"{"id":14,"op":"tts.voices","language":"fr"}"#)
        XCTAssertEqual(numberInt(none["count"]), 0)
        XCTAssertEqual(numberInt(none["total"]), 0)
        for line in [
            #"{"id":15,"op":"tts.voices","language":42}"#,
            #"{"id":15,"op":"tts.voices","language":""}"#,
            #"{"id":15,"op":"tts.voices","language":"bad lang!"}"#,
            #"{"id":15,"op":"tts.voices","limit":0}"#,
            #"{"id":15,"op":"tts.voices","limit":201}"#,
            #"{"id":15,"op":"tts.voices","limit":true}"#
        ] {
            let reply = send(&session, line)
            XCTAssertEqual(reply["code"] as? String, "invalid_args", line)
        }
    }

    func testPermissionRequestOp() {
        let undetermined = makeAudioHarness(permission: .undetermined)
        var undeterminedSession = audioTestSession(undetermined)
        undetermined.permission.requestResult = true
        let granted = send(&undeterminedSession, #"{"id":1,"op":"audio.permission.request"}"#)
        XCTAssertTrue(isJSONBool(granted["ok"], true), "\(granted)")
        XCTAssertEqual(granted["microphone"] as? String, "granted")
        XCTAssertTrue(isJSONBool(granted["granted"], true))
        XCTAssertTrue(isJSONBool(granted["prompted"], true))
        XCTAssertEqual(undetermined.permission.requestCalls, 1)

        let denied = makeAudioHarness(permission: .undetermined)
        var deniedSession = audioTestSession(denied)
        denied.permission.requestResult = false
        let refused = send(&deniedSession, #"{"id":2,"op":"audio.permission.request"}"#)
        XCTAssertEqual(refused["microphone"] as? String, "denied")
        XCTAssertFalse(isJSONBool(refused["granted"], true))
        XCTAssertTrue(isJSONBool(refused["prompted"], true))

        let already = makeAudioHarness(permission: .granted)
        var alreadySession = audioTestSession(already)
        let preflight = send(&alreadySession, #"{"id":3,"op":"audio.permission.request"}"#)
        XCTAssertEqual(preflight["microphone"] as? String, "granted")
        XCTAssertTrue(isJSONBool(preflight["granted"], true))
        XCTAssertFalse(isJSONBool(preflight["prompted"], true))
        XCTAssertEqual(already.permission.requestCalls, 0)

        for line in [
            #"{"id":4,"op":"audio.permission.request","timeout_ms":99}"#,
            #"{"id":4,"op":"audio.permission.request","timeout_ms":60001}"#,
            #"{"id":4,"op":"audio.permission.request","timeout_ms":true}"#
        ] {
            let reply = send(&alreadySession, line)
            XCTAssertEqual(reply["code"] as? String, "invalid_args", line)
        }

        let hanging = makeAudioHarness(permission: .undetermined)
        hanging.permission.autoResolveRequest = false
        var hangingSession = audioTestSession(hanging)
        let timeout = send(&hangingSession, #"{"id":5,"op":"audio.permission.request","timeout_ms":100}"#)
        XCTAssertEqual(timeout["code"] as? String, "timeout")
        XCTAssertTrue((timeout["error"] as? String ?? "").hasPrefix("timeout:"))
        XCTAssertEqual(hanging.permission.requestCalls, 1)
    }

    func testResetAndShutdownStopActiveAudio() {
        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        _ = send(&session, #"{"id":1,"op":"audio.capture.start"}"#)
        _ = send(
            &session,
            #"{"id":2,"op":"audio.play","pcm":"\#(pcmBase64(Array(repeating: 0, count: 480)))"}"#
        )
        _ = send(&session, #"{"id":3,"op":"tts.speak","text":"active"}"#)
        harness.speechBackend.emit(SpeechEvent(kind: .started, utteranceID: "speech-0"))
        let reset = send(&session, #"{"id":4,"op":"reset"}"#)
        XCTAssertTrue(isJSONBool(reset["reset"], true))
        XCTAssertEqual(numberInt(reset["reset_count"]), 1)
        XCTAssertEqual(numberInt(reset["cleared_requests"]), 3)
        XCTAssertEqual(harness.captureBackend.stopCalls, 1)
        XCTAssertEqual(harness.playbackBackend.stopCalls, 1)
        XCTAssertEqual(harness.speechBackend.stopCalls, [.immediate])

        let status = send(&session, #"{"id":5,"op":"audio.status"}"#)
        let capture = status["capture"] as? [String: Any]
        XCTAssertEqual(capture?["state"] as? String, "idle")
        XCTAssertFalse(isJSONBool(capture?["active"], true))
        XCTAssertEqual(numberInt(capture?["queued_frames"]), 0)
        XCTAssertEqual(numberInt(capture?["frames_captured"]), 0)
        XCTAssertEqual(numberInt(capture?["interruptions"]), 0)
        let playback = status["playback"] as? [String: Any]
        XCTAssertEqual(playback?["state"] as? String, "idle")
        XCTAssertEqual(numberInt(playback?["queued_frames"]), 0)
        XCTAssertTrue(playback?["last_end"] is NSNull)
        XCTAssertFalse(isJSONBool(playback?["muted"], true))
        XCTAssertEqual(numberInt(playback?["plays_cancelled"]), 0)
        let speech = status["speech"] as? [String: Any]
        XCTAssertFalse(isJSONBool(speech?["speaking"], true))
        XCTAssertTrue(speech?["current_utterance_id"] is NSNull)
        XCTAssertTrue(speech?["last_event"] is NSNull)
        XCTAssertTrue(speech?["last_audio_end_id"] is NSNull)
        XCTAssertEqual(numberInt(speech?["completed"]), 0)
        XCTAssertEqual(numberInt(speech?["cancelled"]), 0)

        // Utterance IDs stay monotonic after reset.
        let after = send(&session, #"{"id":6,"op":"tts.speak","text":"after"}"#)
        XCTAssertEqual(after["utterance_id"] as? String, "speech-1")
        XCTAssertEqual(after["audio_end_id"] as? String, "system-1")

        // shutdown stops active capture/speech before exiting.
        _ = send(&session, #"{"id":7,"op":"audio.capture.start"}"#)
        guard case .shutdown(let shutdownReply)? = sendOutcome(
            &session, #"{"id":8,"op":"shutdown"}"#
        ) else {
            return XCTFail("expected shutdown outcome")
        }
        XCTAssertTrue(isJSONBool(jsonObject(shutdownReply)["shutdown"], true))
        XCTAssertEqual(harness.captureBackend.stopCalls, 2)
        XCTAssertGreaterThanOrEqual(harness.speechBackend.stopCalls.count, 2)
    }

    func testErrorRepliesNeverLeakPcmOrText() {
        let harness = makeAudioHarness(permission: .granted)
        var session = audioTestSession(harness)
        let secretText = "do-not-echo-this-utterance"
        let reply = send(&session, #"{"id":1,"op":"tts.speak","text":"\#(secretText)","voice":"missing"}"#)
        XCTAssertEqual(Set(reply.keys), ["id", "ok", "code", "error"])
        XCTAssertFalse(String(describing: reply).contains(secretText))

        let secretPcm = Data([1, 2, 3]).base64EncodedString()
        let badPcm = send(&session, #"{"id":2,"op":"audio.play","pcm":"\#(secretPcm)"}"#)
        XCTAssertEqual(badPcm["code"] as? String, "invalid_args")
        XCTAssertEqual(Set(badPcm.keys), ["id", "ok", "code", "error"])
        XCTAssertFalse(String(describing: badPcm).contains(secretPcm))
    }
}
