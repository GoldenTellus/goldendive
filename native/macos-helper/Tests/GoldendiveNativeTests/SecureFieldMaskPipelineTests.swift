import CoreGraphics
import Foundation
import XCTest
@testable import GoldendiveNativeCore

final class SecureFieldMaskPipelineTests: XCTestCase {
    private struct Fixture {
        var session: HelperSession
        let apps: StubRunningApps
        let windows: StubWindowListing
        let displays: StubDisplayCatalog
        let backend: FakeCaptureBackend
        let probe: StubSecureMaskProbe
        let ocr: StubOCRRecognizer
    }

    private func makeFixture(
        decision: SecureMaskDecision = .clear,
        ocr: StubOCRRecognizer = StubOCRRecognizer()
    ) -> Fixture {
        let apps = StubRunningApps()
        apps.resolutions["Demo App"] = .found(
            AXResolvedApp(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        )
        apps.infos[123] = AppInfo(pid: 123, name: "Demo App", bundleID: "com.example.demo")
        let windows = StubWindowListing()
        windows.all = [WindowInfo(
            id: 77, pid: 123, app: "Demo App", title: "Main",
            frame: CGRect(x: 100, y: 200, width: 400, height: 300),
            displayID: 1, scale: 2
        )]
        let displays = StubDisplayCatalog()
        displays.all = [
            StubDisplayCatalog.display(
                id: 1, bounds: CGRect(x: 0, y: 0, width: 1000, height: 500),
                scale: 2, main: true, name: "Main Display"
            )
        ]
        let backend = FakeCaptureBackend()
        let probe = StubSecureMaskProbe(decision: decision)
        let session = opTestSession(
            apps: apps, windows: windows, captureBackend: backend, displays: displays,
            maskProbe: probe, ocr: ocr
        )
        return Fixture(
            session: session, apps: apps, windows: windows, displays: displays,
            backend: backend, probe: probe, ocr: ocr
        )
    }

    private func reply(_ session: inout HelperSession, _ line: String) -> [String: Any] {
        jsonObject(outcomeReply(handleLine(&session, line))!)
    }

    private func imageData(_ reply: [String: Any]) throws -> Data {
        let base64 = try XCTUnwrap(reply["png"] as? String)
        return try XCTUnwrap(Data(base64Encoded: base64))
    }

    func testWindowFrameMasksSecureBoundsBeforeEncodeHashAndOCR() throws {
        let ocr = StubOCRRecognizer(lines: [
            OCRLine(text: "visible", x: 1, y: 2, width: 3, height: 4, confidence: 0.9)
        ])
        var fixture = makeFixture(
            decision: .mask([CGRect(x: 150, y: 250, width: 100, height: 40)]), ocr: ocr
        )
        let reply = reply(
            &fixture.session,
            #"{"id":1,"op":"frame","app":"Demo App","ocr":true}"#
        )
        XCTAssertTrue(isJSONBool(reply["ok"], true))
        XCTAssertEqual(reply["width"] as? Int, 800)
        XCTAssertEqual(reply["height"] as? Int, 600)
        XCTAssertEqual(fixture.probe.requests, [
            SecureMaskRequest(targetPID: 123, kind: .window)
        ])

        let data = try imageData(reply)
        let image = try XCTUnwrap(decodeTestImage(data))
        XCTAssertTrue(samplePixel(image, x: 200, y: 140).isBlack)
        XCTAssertTrue(samplePixel(image, x: 95, y: 95).isBlack)
        XCTAssertFalse(samplePixel(image, x: 10, y: 10).isBlack)
        XCTAssertEqual(reply["hash"] as? String, FNV1a.hex(data))
        let baseline = try XCTUnwrap(fixture.backend.lastEncodedPNG)
        XCTAssertNotEqual(data, baseline)
        XCTAssertNotEqual(reply["hash"] as? String, FNV1a.hex(baseline))

        XCTAssertEqual(ocr.images.count, 1)
        XCTAssertTrue(samplePixel(ocr.images[0], x: 200, y: 140).isBlack)
        XCTAssertFalse(samplePixel(ocr.images[0], x: 10, y: 10).isBlack)
        let text = reply["text"] as? [[String: Any]]
        XCTAssertEqual(text?.first?["text"] as? String, "visible")
    }

    func testDisplayAndRegionMaskMappingAndScaling() throws {
        var fixture = makeFixture(
            decision: .mask([CGRect(x: 100, y: 50, width: 100, height: 50)])
        )
        let full = reply(&fixture.session, #"{"id":1,"op":"fullscreen"}"#)
        XCTAssertTrue(isJSONBool(full["ok"], true))
        XCTAssertEqual(fixture.probe.requests.last, SecureMaskRequest(targetPID: nil, kind: .display))
        let fullImage = try XCTUnwrap(decodeTestImage(try imageData(full)))
        XCTAssertEqual(fullImage.width, 2000)
        XCTAssertTrue(samplePixel(fullImage, x: 300, y: 150).isBlack)
        XCTAssertFalse(samplePixel(fullImage, x: 10, y: 10).isBlack)

        let scaled = reply(
            &fixture.session, #"{"id":2,"op":"display_frame","display":1,"max_width":500}"#
        )
        XCTAssertTrue(isJSONBool(scaled["ok"], true))
        let scaledImage = try XCTUnwrap(decodeTestImage(try imageData(scaled)))
        XCTAssertEqual(scaledImage.width, 500)
        XCTAssertTrue(samplePixel(scaledImage, x: 75, y: 37).isBlack)
        XCTAssertFalse(samplePixel(scaledImage, x: 2, y: 2).isBlack)

        fixture.probe.decision = .mask([
            CGRect(x: 150, y: 75, width: 50, height: 25)
        ])
        let region = reply(
            &fixture.session,
            #"{"id":3,"op":"region","region":[100,50,200,100]}"#
        )
        XCTAssertTrue(isJSONBool(region["ok"], true))
        XCTAssertEqual(fixture.probe.requests.last, SecureMaskRequest(targetPID: nil, kind: .region))
        let regionImage = try XCTUnwrap(decodeTestImage(try imageData(region)))
        XCTAssertEqual(regionImage.width, 400)
        XCTAssertEqual(regionImage.height, 200)
        XCTAssertTrue(samplePixel(regionImage, x: 150, y: 75).isBlack)
        XCTAssertFalse(samplePixel(regionImage, x: 5, y: 5).isBlack)
    }

    func testClearDecisionPassesFramesUnchangedAndStillProbesAllOps() throws {
        var fixture = makeFixture(decision: .clear)
        let frame = reply(
            &fixture.session, #"{"id":1,"op":"frame","app":"Demo App"}"#
        )
        XCTAssertTrue(isJSONBool(frame["ok"], true))
        let data = try imageData(frame)
        XCTAssertEqual(data, try XCTUnwrap(fixture.backend.lastEncodedPNG))
        XCTAssertEqual(frame["hash"] as? String, FNV1a.hex(data))
        let image = try XCTUnwrap(decodeTestImage(data))
        XCTAssertFalse(samplePixel(image, x: 200, y: 140).isBlack)

        _ = reply(&fixture.session, #"{"id":2,"op":"screenshot","window":77}"#)
        _ = reply(&fixture.session, #"{"id":3,"op":"screenshot","display":1}"#)
        _ = reply(&fixture.session, #"{"id":4,"op":"region","region":[0,0,10,10]}"#)
        _ = reply(&fixture.session, #"{"id":5,"op":"hash","app":"Demo App"}"#)
        XCTAssertEqual(fixture.probe.requests.count, 5)
        XCTAssertEqual(fixture.probe.requests[0], SecureMaskRequest(targetPID: 123, kind: .window))
        XCTAssertEqual(fixture.probe.requests[1], SecureMaskRequest(targetPID: 123, kind: .window))
        XCTAssertEqual(fixture.probe.requests[2], SecureMaskRequest(targetPID: nil, kind: .display))
        XCTAssertEqual(fixture.probe.requests[3], SecureMaskRequest(targetPID: nil, kind: .region))
        XCTAssertEqual(fixture.probe.requests[4], SecureMaskRequest(targetPID: 123, kind: .window))
    }

    func testWithholdReturnsStructuredErrorAndNeverEncodesOrOCRs() throws {
        let captureLines = [
            #"{"id":1,"op":"frame","app":"Demo App","ocr":true}"#,
            #"{"id":2,"op":"hash","app":"Demo App"}"#,
            #"{"id":3,"op":"screenshot","app":"Demo App"}"#,
            #"{"id":4,"op":"fullscreen"}"#,
            #"{"id":5,"op":"display_frame","display":1}"#,
            #"{"id":6,"op":"region","region":[0,0,10,10]}"#
        ]
        let reasons = [
            "accessibility permission is not granted",
            "secure event input is enabled",
            "web/iframe element budget exceeded",
            "probe failure"
        ]
        for reason in reasons {
            let ocr = StubOCRRecognizer()
            var fixture = makeFixture(decision: .withhold(reason), ocr: ocr)
            for line in captureLines {
                let out = reply(&fixture.session, line)
                XCTAssertTrue(isJSONBool(out["ok"], false), line)
                XCTAssertEqual(out["code"] as? String, "denied", line)
                XCTAssertEqual(
                    out["error"] as? String,
                    "denied: secure_frame_withheld: \(reason)", line
                )
                XCTAssertNil(out["png"])
                XCTAssertNil(out["jpeg"])
                XCTAssertNil(out["hash"])
                XCTAssertNil(out["text"])
                XCTAssertNil(out["bytes"])
                XCTAssertNil(out["width"])
                XCTAssertNil(out["height"])
            }
            XCTAssertTrue(fixture.backend.windowCalls.isEmpty, reason)
            XCTAssertTrue(fixture.backend.displayCalls.isEmpty, reason)
            XCTAssertTrue(ocr.images.isEmpty, reason)
            XCTAssertEqual(fixture.probe.requests.count, captureLines.count, reason)
        }
    }
}
