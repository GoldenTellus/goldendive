import XCTest
@testable import GoldendiveNativeCore

final class AudioPcmTests: XCTestCase {
    func testAudioFormatValidationAndFrameMath() throws {
        let standard = AudioFormat.defaultPcm
        XCTAssertTrue(standard.isValid)
        XCTAssertNoThrow(try standard.validate())
        XCTAssertEqual(standard.sampleRateHz, 24_000)
        XCTAssertEqual(standard.channels, 1)
        XCTAssertEqual(standard.bitsPerSample, 16)
        XCTAssertEqual(standard.samplesPerFrame(frameMs: 20), 480)
        XCTAssertEqual(standard.frameBytes(frameMs: 20), 960)
        XCTAssertEqual(AudioFormat(sampleRateHz: 16_000).samplesPerFrame(frameMs: 20), 320)
        XCTAssertEqual(AudioFormat(sampleRateHz: 48_000).samplesPerFrame(frameMs: 20), 960)
        XCTAssertEqual(AudioFormat(sampleRateHz: 8_000).samplesPerFrame(frameMs: 1), 8)
        XCTAssertEqual(AudioFormat(sampleRateHz: 192_000).samplesPerFrame(frameMs: 500), 96_000)

        XCTAssertEqual(standard.samplesPerFrame(frameMs: 0), 0)
        XCTAssertEqual(standard.samplesPerFrame(frameMs: 1_001), 0)
        XCTAssertEqual(AudioFormat(sampleRateHz: 192_000).samplesPerFrame(frameMs: 1_000), 0)

        XCTAssertThrowsError(try AudioFormat(sampleRateHz: 4_000).validate()) { error in
            XCTAssertEqual(error as? AudioError, .invalidArgs(
                "sample_rate must be between 8000 and 192000 Hz"
            ))
        }
        XCTAssertThrowsError(try AudioFormat(sampleRateHz: 193_000).validate())
        XCTAssertEqual(
            errorCode { try AudioFormat(channels: 2).validate() }, "unsupported"
        )
        XCTAssertEqual(
            errorCode { try AudioFormat(bitsPerSample: 8).validate() }, "unsupported"
        )
    }

    func testPcmFrameValidationAndMetadata() throws {
        let frame = try AudioPcmFrame.validated(
            seq: 3, timestampMs: 60, sampleRateHz: 24_000, samples: Array(repeating: 100, count: 480)
        )
        XCTAssertEqual(frame.byteCount, 960)
        XCTAssertEqual(frame.durationMs, 20)
        XCTAssertEqual(frame.rmsNormalized, 100.0 / 32_768.0, accuracy: 0.0001)
        XCTAssertNoThrow(try frame.validate())

        XCTAssertThrowsError(try AudioPcmFrame.validated(
            seq: 0, timestampMs: 0, sampleRateHz: 24_000, samples: []
        ))
        XCTAssertThrowsError(try AudioPcmFrame.validated(
            seq: 0, timestampMs: 0, sampleRateHz: 24_000,
            samples: Array(repeating: 0, count: AudioConstants.maxFrameSamples + 1)
        ))
        XCTAssertThrowsError(try AudioPcmFrame.validated(
            seq: 0, timestampMs: 0, sampleRateHz: 100, samples: [1]
        ))
        let invalid = AudioPcmFrame(seq: 0, timestampMs: 0, sampleRateHz: 24_000, samples: [])
        XCTAssertFalse(invalid.isValid)
        XCTAssertThrowsError(try invalid.validate())
    }

    func testPcm16LittleEndianEncodingMatchesRustContract() {
        let samples: [Int16] = [1, -1, 0x1234, Int16.min]
        let data = PCMConversion.pcm16LE(from: samples)
        XCTAssertEqual(Array(data), [0x01, 0x00, 0xFF, 0xFF, 0x34, 0x12, 0x00, 0x80])
        XCTAssertEqual(PCMConversion.samplesFromPCM16LE(data), samples)
        XCTAssertEqual(PCMConversion.samplesFromPCM16LE(Data([0x01, 0x00, 0xFF])), [1])
        XCTAssertEqual(PCMConversion.samplesFromPCM16LE(Data()), [])

        let frame = AudioPcmFrame(
            seq: 0, timestampMs: 0, sampleRateHz: 24_000, samples: samples
        )
        XCTAssertEqual(frame.pcm16LE(), data)
    }

    func testFloatConversionClampsAndSanitizesNaN() {
        XCTAssertEqual(
            PCMConversion.pcm16(fromMonoFloat: [0, 0.5, 1.0, -1.0, 2.0, -2.0, .nan, .infinity, -.infinity]),
            [0, 16_384, 32_767, -32_767, 32_767, -32_767, 0, 0, 0]
        )
        XCTAssertEqual(
            PCMConversion.floatSamples(fromPCM16: [0, 16_384, -32_768]),
            [0, 0.5, -1.0]
        )
        XCTAssertEqual(PCMConversion.pcm16(fromChannels: []), [])
        XCTAssertEqual(PCMConversion.monoFloat(fromChannels: []), [])
    }

    func testMonoDownmixAveragesChannels() {
        let stereo: [[Float]] = [[1.0, 0.0, -1.0], [0.0, 1.0, -1.0]]
        XCTAssertEqual(PCMConversion.monoFloat(fromChannels: stereo), [0.5, 0.5, -1.0])
        XCTAssertEqual(
            PCMConversion.monoFloat(fromChannels: [[0.5, 0.5], [0.5]]),
            [0.5, 0.5]
        )
        XCTAssertEqual(
            PCMConversion.pcm16(fromChannels: [[0.5], [0.5]]),
            [16_384]
        )
        XCTAssertEqual(PCMConversion.monoFloat(fromChannels: [[], []]), [])
    }

    func testLinearResampling() {
        let identity = Array(0..<10).map(Int16.init)
        XCTAssertEqual(PCMConversion.resample(identity, from: 24_000, to: 24_000), identity)
        XCTAssertEqual(PCMConversion.resample([], from: 24_000, to: 48_000), [])
        XCTAssertEqual(PCMConversion.resample(identity, from: 0, to: 48_000), [])

        let upFloat = PCMConversion.resampleFloat([0, 1], from: 8_000, to: 16_000)
        XCTAssertEqual(upFloat, [0, 0.5, 1, 1])
        let downFloat = PCMConversion.resampleFloat([0, 1, 2, 3], from: 16_000, to: 8_000)
        XCTAssertEqual(downFloat, [0, 2])

        let up = PCMConversion.resample([0, 10_000], from: 8_000, to: 16_000)
        XCTAssertEqual(up, [0, 5_000, 10_000, 10_000])
        let down = PCMConversion.resample([0, 1_000, 2_000, 3_000], from: 16_000, to: 8_000)
        XCTAssertEqual(down, [0, 2_000])
    }

    func testBoundedQueuePolicies() {
        var queue = BoundedFrameQueue<Int>(capacity: 3, policy: .dropOldest)
        XCTAssertEqual(queue.push(1), .accepted)
        XCTAssertEqual(queue.push(2), .accepted)
        XCTAssertEqual(queue.push(3), .accepted)
        XCTAssertEqual(queue.push(4), .droppedOldest)
        XCTAssertEqual(queue.elements, [2, 3, 4])
        XCTAssertEqual(queue.count, 3)
        XCTAssertEqual(queue.droppedCount, 1)
        XCTAssertEqual(queue.popFirst(), 2)
        XCTAssertEqual(queue.removeAll(), [3, 4])
        XCTAssertTrue(queue.isEmpty)

        var newest = BoundedFrameQueue<Int>(capacity: 2, policy: .dropNewest)
        XCTAssertEqual(newest.push(1), .accepted)
        XCTAssertEqual(newest.push(2), .accepted)
        XCTAssertEqual(newest.push(3), .droppedNewest)
        XCTAssertEqual(newest.elements, [1, 2])
        XCTAssertEqual(newest.droppedCount, 1)

        var reject = BoundedFrameQueue<Int>(capacity: 1, policy: .reject)
        XCTAssertEqual(reject.push(1), .accepted)
        XCTAssertEqual(reject.push(2), .rejectedFull)
        XCTAssertEqual(reject.rejectedCount, 1)
        XCTAssertEqual(reject.droppedCount, 0)

        var zero = BoundedFrameQueue<Int>(capacity: 0, policy: .dropOldest)
        XCTAssertEqual(zero.push(1), .rejectedFull)
        XCTAssertEqual(zero.rejectedCount, 1)
    }

    func testPCMFrameAssemblerSplitsAndFlushes() throws {
        var assembler = PCMFrameAssembler(sampleRateHz: 24_000, frameSamples: 480)
        XCTAssertTrue(assembler.isValid)
        XCTAssertEqual(assembler.append(Array(repeating: 1, count: 300)), [])
        XCTAssertEqual(assembler.bufferedSamples, 300)
        let frames = assembler.append(Array(repeating: 2, count: 700))
        XCTAssertEqual(frames.count, 2)
        XCTAssertEqual(frames[0].seq, 0)
        XCTAssertEqual(frames[0].timestampMs, 0)
        XCTAssertEqual(frames[0].samples.count, 480)
        XCTAssertEqual(frames[0].samples.first, 1)
        XCTAssertEqual(frames[0].samples.last, 2)
        XCTAssertEqual(frames[1].seq, 1)
        XCTAssertEqual(frames[1].timestampMs, 20)
        XCTAssertEqual(frames[1].samples.count, 480)
        XCTAssertEqual(frames[1].samples.first, 2)
        XCTAssertEqual(assembler.bufferedSamples, 40)

        let tail = assembler.flush()
        XCTAssertEqual(tail?.seq, 2)
        XCTAssertEqual(tail?.timestampMs, 40)
        XCTAssertEqual(tail?.samples.count, 40)
        XCTAssertNil(assembler.flush())
        XCTAssertEqual(assembler.bufferedSamples, 0)

        _ = assembler.append(Array(repeating: 3, count: 480))
        assembler.reset()
        XCTAssertEqual(assembler.bufferedSamples, 0)
        let next = assembler.append(Array(repeating: 4, count: 480))
        XCTAssertEqual(next.first?.seq, 0)

        var invalid = PCMFrameAssembler(sampleRateHz: 24_000, frameSamples: 0)
        XCTAssertFalse(invalid.isValid)
        XCTAssertEqual(invalid.append([1, 2, 3]), [])
    }

    func testCaptureConfigValidation() throws {
        XCTAssertNoThrow(try AudioCaptureConfig.default.validate())
        XCTAssertEqual(AudioCaptureConfig.default.frameSamples, 480)
        XCTAssertEqual(AudioCaptureConfig.default.maxQueueFrames, 64)

        XCTAssertThrowsError(try AudioCaptureConfig(
            format: AudioFormat(sampleRateHz: 500), frameMs: 20, maxQueueFrames: 8
        ).validate())
        XCTAssertThrowsError(try AudioCaptureConfig(frameMs: 0).validate())
        XCTAssertThrowsError(try AudioCaptureConfig(frameMs: 1_001).validate())
        XCTAssertThrowsError(try AudioCaptureConfig(format: AudioFormat(sampleRateHz: 192_000), frameMs: 600).validate()) {
            XCTAssertTrue("\($0)".contains("exceeds max 96000"))
        }
        XCTAssertThrowsError(try AudioCaptureConfig(maxQueueFrames: 0).validate())
        XCTAssertThrowsError(try AudioCaptureConfig(maxQueueFrames: 4_097).validate())
    }

    private func errorCode(_ body: () throws -> Void) -> String? {
        do {
            try body()
            return nil
        } catch let error as AudioError {
            return error.helperError().code
        } catch {
            return "other"
        }
    }
}
