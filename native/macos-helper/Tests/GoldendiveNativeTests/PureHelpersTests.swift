import CoreGraphics
import XCTest
@testable import GoldendiveNativeCore

final class PureHelpersTests: XCTestCase {
    func testJSONSupportRejectsBoolsAndFractionsForInts() {
        XCTAssertEqual(JSONSupport.int(NSNumber(value: 7)), 7)
        XCTAssertNil(JSONSupport.int(NSNumber(value: true)))
        XCTAssertNil(JSONSupport.int(NSNumber(value: 1.5)))
        XCTAssertEqual(JSONSupport.double(NSNumber(value: 1.5)), 1.5)
        XCTAssertNil(JSONSupport.double(NSNumber(value: false)))
        XCTAssertEqual(JSONSupport.bool(NSNumber(value: true)), true)
        XCTAssertNil(JSONSupport.bool(NSNumber(value: 1)))
        XCTAssertEqual(JSONSupport.point([10, 20]), CGPoint(x: 10, y: 20))
        XCTAssertEqual(JSONSupport.point(["x": 3, "y": 4]), CGPoint(x: 3, y: 4))
        XCTAssertNil(JSONSupport.point([true, 1]))
        XCTAssertEqual(
            JSONSupport.rect(["x": 1, "y": 2, "width": 3, "height": 4]),
            CGRect(x: 1, y: 2, width: 3, height: 4)
        )
        XCTAssertEqual(
            JSONSupport.rect([1, 2, 3, 4]), CGRect(x: 1, y: 2, width: 3, height: 4)
        )
        XCTAssertEqual(JSONSupport.rect("10,20,30,40"), CGRect(x: 10, y: 20, width: 30, height: 40))
        XCTAssertNil(JSONSupport.rect([1, 2, 0, 4]))
        XCTAssertEqual(HelperText.sanitize("a\nb\tc", limit: 10), "a b c")
        XCTAssertTrue(HelperText.sanitize(String(repeating: "x", count: 20), limit: 5).hasSuffix("..."))
    }

    func testFNV1aMatchesKnownVectors() {
        XCTAssertEqual(FNV1a.hex(Data()), "811c9dc5")
        XCTAssertEqual(FNV1a.hex(Data("a".utf8)), "e40c292c")
        XCTAssertEqual(FNV1a.hex(Data("foobar".utf8)), "bf9cf968")
    }

    func testCoordinateConversionsAndScaling() {
        let frame = CGRect(x: 100, y: 200, width: 400, height: 300)
        let size = CGSize(width: 800, height: 600)
        let global = InputCoordinates.windowLocalPixelToGlobal(
            pixelPoint: CGPoint(x: 400, y: 300), windowFrame: frame, frameSize: size
        )
        XCTAssertEqual(global, CGPoint(x: 300, y: 350))
        XCTAssertEqual(
            InputCoordinates.globalToWindowLocalPixel(
                globalPoint: global, windowFrame: frame, frameSize: size
            ),
            CGPoint(x: 400, y: 300)
        )
        XCTAssertEqual(
            InputCoordinates.resolveGlobalPoint(point: global, windowFrame: nil, frameSize: nil),
            global
        )
        XCTAssertEqual(
            CaptureGeometry.scaledSize(native: CGSize(width: 800, height: 600), maxWidth: 400),
            CGSize(width: 400, height: 300)
        )
        XCTAssertEqual(
            CaptureGeometry.scaledSize(native: CGSize(width: 800, height: 600), maxWidth: 1000),
            CGSize(width: 800, height: 600)
        )
        XCTAssertEqual(CaptureGeometry.effectiveScale(pixelWidth: 400, pointWidth: 200), 2.0)
        let displayBounds = CGRect(x: 0, y: 0, width: 1000, height: 500)
        let crop = CaptureGeometry.cropRect(
            region: CGRect(x: 10, y: 20, width: 100, height: 50),
            displayBounds: displayBounds,
            capturePixelSize: CGSize(width: 2000, height: 1000)
        )
        XCTAssertEqual(crop, CGRect(x: 20, y: 40, width: 200, height: 100))
        XCTAssertNil(CaptureGeometry.cropRect(
            region: CGRect(x: 950, y: 20, width: 100, height: 50),
            displayBounds: displayBounds,
            capturePixelSize: CGSize(width: 2000, height: 1000)
        ))
    }

    func testKeyMappingParsesNamesChordsModifiersAndSymbols() throws {
        let enter = try KeyMapping.parse("Return")
        XCTAssertEqual(enter.keyCode, 36)
        XCTAssertEqual(enter.characters, "\r")
        let chord = try KeyMapping.parse("cmd+shift+t")
        XCTAssertEqual(chord.keyCode, 17)
        XCTAssertTrue(chord.flags.contains(.maskCommand))
        XCTAssertTrue(chord.flags.contains(.maskShift))
        XCTAssertEqual(chord.characters, "T")
        let tab = try KeyMapping.parse("ctrl+Tab")
        XCTAssertEqual(tab.keyCode, 48)
        XCTAssertEqual(tab.flags, .maskControl)
        let upper = try KeyMapping.parse("A")
        XCTAssertEqual(upper.keyCode, 0)
        XCTAssertTrue(upper.flags.contains(.maskShift))
        let bang = try KeyMapping.parse("!")
        XCTAssertEqual(bang.keyCode, 18)
        XCTAssertTrue(bang.flags.contains(.maskShift))
        let star = try KeyMapping.parse("asterisk")
        XCTAssertEqual(star.keyCode, 28)
        XCTAssertEqual(star.characters, "*")
        XCTAssertThrowsError(try KeyMapping.parse("hyper+a")) { error in
            XCTAssertEqual(error as? KeySpecError, .unknownModifier("hyper"))
        }
        XCTAssertThrowsError(try KeyMapping.parse("nope")) { error in
            XCTAssertEqual(error as? KeySpecError, .unknownKey("nope"))
        }
    }

    func testTextPlanHandlesUnicodeNewlinesTabsAndShiftedASCII() {
        let strokes = TextPlan.strokes(for: "你🙂a\n\t!")
        XCTAssertEqual(strokes.count, 6)
        XCTAssertEqual(strokes[0].keyCode, 0)
        XCTAssertEqual(strokes[0].unicode, Array("你".utf16))
        XCTAssertEqual(strokes[1].keyCode, 0)
        XCTAssertEqual(strokes[1].unicode, Array("🙂".utf16))
        XCTAssertEqual(strokes[1].unicode.count, 2)
        XCTAssertEqual(strokes[2].keyCode, 0)
        XCTAssertEqual(strokes[2].flagsRaw, 0)
        XCTAssertEqual(strokes[3].keyCode, 36)
        XCTAssertEqual(strokes[3].unicode, Array("\r".utf16))
        XCTAssertEqual(strokes[4].keyCode, 48)
        XCTAssertEqual(strokes[5].keyCode, 18)
        XCTAssertEqual(strokes[5].flagsRaw, CGEventFlags.maskShift.rawValue)
    }

    func testMouseAndScrollPlans() {
        let click = MousePlan.click(
            at: CGPoint(x: 10, y: 20), button: .left, count: 2, holdMs: 30, flagsRaw: 0
        )
        XCTAssertEqual(click.first, .move(CGPoint(x: 10, y: 20)))
        let downs = click.filter { if case .down = $0 { return true }; return false }
        let ups = click.filter { if case .up = $0 { return true }; return false }
        XCTAssertEqual(downs.count, 2)
        XCTAssertEqual(ups.count, 2)
        XCTAssertTrue(click.contains(.pause(milliseconds: 30)))
        let drag = MousePlan.drag(from: CGPoint(x: 0, y: 0), to: CGPoint(x: 14, y: 28), steps: 14)
        let dragSteps = drag.filter { if case .drag = $0 { return true }; return false }
        XCTAssertEqual(dragSteps.count, 14)
        XCTAssertEqual(dragSteps.last, .drag(
            point: CGPoint(x: 14, y: 28), delta: CGPoint(x: 1, y: 2), flagsRaw: 0
        ))
        let ticks = ScrollPlan.ticks(direction: "down", pages: 1)
        XCTAssertEqual(ticks.count, 6)
        XCTAssertEqual(ticks.reduce(0) { $0 + Int(-$1.dy) }, 360)
        XCTAssertTrue(ticks.allSatisfy { $0.dy <= 0 && $0.dx == 0 })
        XCTAssertEqual(ScrollPlan.normDirection("LEFT"), "left")
        XCTAssertNil(ScrollPlan.normDirection("sideways"))
    }

    func testDisplayMirrorGroupingAndStatus() {
        let groups = DisplayMirroring.groups(entries: [
            (1, nil), (2, 1), (3, nil), (4, 3), (5, 1)
        ])
        XCTAssertEqual(groups, [[1, 2, 5], [3, 4]])
        let displays = [
            StubDisplayCatalog.display(id: 1, bounds: CGRect(x: 0, y: 0, width: 100, height: 100), main: true),
            StubDisplayCatalog.display(
                id: 2, bounds: CGRect(x: 0, y: 0, width: 100, height: 100), mirrorOf: 1
            )
        ]
        let status = DisplayMirroring.mirrorStatusPayload(displays: displays)
        XCTAssertEqual(status["mirrored"] as? Bool, true)
        let groupsOut = status["mirror_groups"] as? [[String: Any]]
        XCTAssertEqual(groupsOut?.first?["master"] as? Int, 1)
        XCTAssertEqual(groupsOut?.first?["ids"] as? [Int], [1, 2])
        XCTAssertEqual(groupsOut?.first?["mirrors"] as? [Int], [2])
    }

    func testOCRGeometryConvertsNormalizedBottomLeftToPixelTopLeft() {
        let line = OCRGeometry.convert(
            text: "hello", boundingBox: CGRect(x: 0.1, y: 0.2, width: 0.3, height: 0.4),
            confidence: 0.9, imageWidth: 1000, imageHeight: 500
        )
        XCTAssertEqual(line.text, "hello")
        XCTAssertEqual(line.x, 100, accuracy: 0.001)
        XCTAssertEqual(line.y, 200, accuracy: 0.001)
        XCTAssertEqual(line.width, 300, accuracy: 0.001)
        XCTAssertEqual(line.height, 200, accuracy: 0.001)
        XCTAssertEqual(line.confidence, 0.9, accuracy: 0.001)
    }

    func testTypingTargetDecisionsAndSecureRedaction() {
        XCTAssertEqual(TypingTarget.pick(clicked: true, focused: true, fields: 5), .clicked)
        XCTAssertEqual(TypingTarget.pick(clicked: false, focused: true, fields: 5), .focused)
        XCTAssertEqual(TypingTarget.pick(clicked: false, focused: false, fields: 1), .only)
        XCTAssertNil(TypingTarget.pick(clicked: false, focused: false, fields: 2))
        XCTAssertTrue(TypingTarget.ambiguous(clicked: false, focused: false, fields: 2))
        XCTAssertFalse(TypingTarget.ambiguous(clicked: true, focused: false, fields: 2))
        XCTAssertTrue(TypingTarget.clickPutFocus(focusedRole: "AXTextField", depth: 0))
        XCTAssertFalse(TypingTarget.clickPutFocus(focusedRole: "AXWebArea", depth: 1))
        XCTAssertFalse(TypingTarget.clickPutFocus(focusedRole: "AXGroup", depth: 5))
        XCTAssertEqual(TypingTarget.trailingBreaks("hello\n\n"), 2)
        XCTAssertNil(TypingTarget.trailingBreaks("\n\n"))
        XCTAssertTrue(
            TypingTarget.refusal(app: "Chat", fields: 2, focusedRole: "AXGroup")
                .contains("2 text fields")
        )
        XCTAssertTrue(TypingTarget.secureRefusal().contains("secure"))

        let secureReport = TypingTargetReportBuilder.build(TypingTargetFacts(
            foundTarget: true, fields: 1, focusedRole: "AXTextField",
            focusSecure: true, targetSecure: true, source: .focused,
            refusal: nil, role: "AXTextField", label: "Password", multiline: false,
            window: "Login", appName: "Demo"
        ))
        XCTAssertTrue(secureReport.secure)
        XCTAssertTrue(secureReport.focusSecure)
        XCTAssertFalse(secureReport.found)
        XCTAssertNil(secureReport.label)
        XCTAssertNil(secureReport.source)
        XCTAssertNotNil(secureReport.refusal)
        let json = secureReport.jsonObject()
        XCTAssertNil(json["label"])
        XCTAssertEqual(json["secure"] as? Bool, true)
        XCTAssertEqual(json["focus_secure"] as? Bool, true)
        XCTAssertEqual(json["focused_role"] as? String, "AXTextField")

        let ambiguousReport = TypingTargetReportBuilder.build(TypingTargetFacts(
            foundTarget: false, fields: 3, focusedRole: "AXGroup",
            window: "Chat", appName: "ChatApp"
        ))
        XCTAssertNotNil(ambiguousReport.refusal)
        XCTAssertFalse(ambiguousReport.found)
    }

    func testSessionGate() {
        let uid: UInt32 = 501
        XCTAssertEqual(SessionGate.block(session: nil, consoleLocked: nil, consoleUsers: nil, uid: uid), .noSession)
        XCTAssertEqual(SessionGate.block(
            session: ["kCGSSessionOnConsoleKey": false], consoleLocked: nil,
            consoleUsers: nil, uid: uid
        ), .notOnConsole)
        XCTAssertEqual(SessionGate.block(
            session: ["kCGSSessionOnConsoleKey": true, "CGSSessionScreenIsLocked": true],
            consoleLocked: false, consoleUsers: nil, uid: uid
        ), .locked)
        XCTAssertEqual(SessionGate.block(
            session: ["kCGSSessionOnConsoleKey": true], consoleLocked: true,
            consoleUsers: nil, uid: uid
        ), .locked)
        XCTAssertEqual(SessionGate.block(
            session: ["kCGSSessionOnConsoleKey": true], consoleLocked: false,
            consoleUsers: [["kCGSSessionUserIDKey": 501, "kCGSSessionOnConsoleKey": false]],
            uid: uid
        ), .notOnConsole)
        XCTAssertNil(SessionGate.block(
            session: ["kCGSSessionOnConsoleKey": true], consoleLocked: false,
            consoleUsers: [["kCGSSessionUserIDKey": 501, "kCGSSessionOnConsoleKey": true]],
            uid: uid
        ))
    }

    func testActionMapAndQueryFilterAndCaptureOptions() {
        XCTAssertEqual(AXActionMap.canonical("press"), "AXPress")
        XCTAssertEqual(AXActionMap.canonical("AXShowMenu"), "AXShowMenu")
        XCTAssertEqual(AXActionMap.canonical("focus"), "AXFocus")
        XCTAssertNil(AXActionMap.canonical("deleteEverything"))

        let element = AXElementInfo(
            n: 2, role: "button", title: "Save", label: "Save Document",
            id: "save-button", x: 1, y: 2, w: 3, h: 4, depth: 1
        )
        XCTAssertTrue(AXQueryFilter(role: "AXButton").matches(element))
        XCTAssertTrue(AXQueryFilter(role: "button").matches(element))
        XCTAssertTrue(AXQueryFilter(text: "save").matches(element))
        XCTAssertFalse(AXQueryFilter(text: "sav", exact: true).matches(element))
        XCTAssertTrue(AXQueryFilter(text: "save", exact: true).matches(element))
        XCTAssertTrue(AXQueryFilter(title: "Save", exact: true).matches(element))
        XCTAssertTrue(AXQueryFilter(id: "save-button").matches(element))
        XCTAssertFalse(AXQueryFilter(role: "window").matches(element))
        XCTAssertEqual(
            AXQueryFilter.parse(["role": "button", "text": "save", "match": "exact"]),
            AXQueryFilter(role: "button", text: "save", exact: true)
        )
        XCTAssertNil(AXQueryFilter.parse(["role": 3]))

        let options = try? CaptureRequestOptions.parse([
            "max_width": 640, "format": "jpg", "quality": 0.5, "ocr": true
        ])
        XCTAssertEqual(options?.maxWidth, 640)
        XCTAssertEqual(options?.format, .jpeg)
        XCTAssertEqual(options?.quality, 0.5)
        XCTAssertEqual(options?.ocr, true)
        XCTAssertThrowsError(try CaptureRequestOptions.parse(["max_width": 0]))
        XCTAssertThrowsError(try CaptureRequestOptions.parse(["format": "gif"]))
        XCTAssertThrowsError(try CaptureRequestOptions.parse(["quality": 2]))
        XCTAssertThrowsError(try CaptureRequestOptions.parse(["ocr": "yes"]))
    }

    func testCaptureStoreTokensOwnersAndStaleness() throws {
        let store = AXCaptureStore(maxRecords: 4)
        let elements = [
            AXElementInfo(n: 1, role: "window", title: "Main", x: 10, y: 20, w: 300, h: 200, depth: 0),
            AXElementInfo(n: 2, role: "button", title: "Go", x: 20, y: 30, w: 40, h: 20, depth: 1)
        ]
        store.store(AXCaptureRecord(
            captureID: "c1", table: "t1", pid: 100, app: "Demo", bundleID: nil,
            elements: elements, truncated: false
        ))
        let match = try store.lookup(captureID: nil, token: "c1:2", index: nil, pid: 100)
        XCTAssertEqual(match.element.title, "Go")
        XCTAssertEqual(match.captureID, "c1")
        let latest = try store.lookup(captureID: nil, token: nil, index: 1, pid: 100)
        XCTAssertEqual(latest.element.role, "window")
        XCTAssertThrowsError(try store.lookup(captureID: "c9", token: nil, index: 1, pid: 100)) {
            XCTAssertEqual($0 as? AXCaptureError, .stale("capture c9 is stale; take a new ax snapshot"))
        }
        XCTAssertThrowsError(try store.lookup(captureID: "c1", token: nil, index: 1, pid: 999)) {
            XCTAssertEqual($0 as? AXCaptureError, .stale("capture c1 belongs to another app"))
        }
        XCTAssertThrowsError(try store.lookup(captureID: "c1", token: nil, index: 3, pid: 100)) {
            XCTAssertEqual($0 as? AXCaptureError, .notFound("element index 3 not in capture c1"))
        }
        XCTAssertThrowsError(try store.lookup(captureID: nil, token: "bad", index: nil, pid: 100)) {
            guard case .notFound = $0 as? AXCaptureError else { return XCTFail("expected notFound") }
        }
        XCTAssertEqual(AXCaptureToken.parse("c7:17"), AXCaptureToken(captureID: "c7", index: 17))
        XCTAssertNil(AXCaptureToken.parse("x7:17"))
        XCTAssertNil(AXCaptureToken.parse("c7:0"))
        XCTAssertEqual(AXCaptureToken.format(captureID: "c7", index: 17), "c7:17")

        for index in 2...5 {
            store.store(AXCaptureRecord(
                captureID: "c\(index)", table: "t\(index)", pid: 100, app: "Demo",
                bundleID: nil, elements: elements, truncated: false
            ))
        }
        XCTAssertNil(store.record(for: "c1"))
        XCTAssertNotNil(store.record(for: "c5"))
    }
}
