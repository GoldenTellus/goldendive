import XCTest
@testable import GoldendiveNativeCore

final class AXAppSelectionTests: XCTestCase {
    private let candidates = [
        AXAppCandidate(pid: 100, name: "Safari", displayName: "Safari", bundleID: "com.apple.Safari"),
        AXAppCandidate(pid: 200, name: "备忘录", displayName: "Notes", bundleID: "com.apple.Notes"),
        AXAppCandidate(pid: 300, name: "Helper", displayName: "Helper", bundleID: "com.example.helper"),
        AXAppCandidate(pid: 301, name: "Helper", displayName: "Helper", bundleID: "com.example.helper")
    ]

    func testResolvesUniqueBundleIdentifier() {
        let result = AXAppSelection.resolve(query: "com.apple.Safari", candidates: candidates)
        XCTAssertEqual(result, .found(AXResolvedApp(pid: 100, name: "Safari", bundleID: "com.apple.Safari")))
    }

    func testResolvesLocalizedNameCaseInsensitively() {
        let safari = AXAppSelection.resolve(query: "  SAFARI  ", candidates: candidates)
        XCTAssertEqual(safari, .found(AXResolvedApp(pid: 100, name: "Safari", bundleID: "com.apple.Safari")))
        let notes = AXAppSelection.resolve(query: "备忘录", candidates: candidates)
        XCTAssertEqual(notes, .found(AXResolvedApp(pid: 200, name: "备忘录", bundleID: "com.apple.Notes")))
    }

    func testResolvesBundleDisplayNameFallback() {
        let notes = AXAppSelection.resolve(query: "notes", candidates: candidates)
        XCTAssertEqual(notes, .found(AXResolvedApp(pid: 200, name: "备忘录", bundleID: "com.apple.Notes")))
    }

    func testUnknownOrEmptyQueryIsNotFound() {
        XCTAssertEqual(AXAppSelection.resolve(query: "Missing", candidates: candidates), .notFound)
        XCTAssertEqual(AXAppSelection.resolve(query: "", candidates: candidates), .notFound)
        XCTAssertEqual(AXAppSelection.resolve(query: "   ", candidates: candidates), .notFound)
        XCTAssertEqual(AXAppSelection.resolve(query: "Safari", candidates: []), .notFound)
    }

    func testDuplicateNameOrBundleIsAmbiguous() {
        XCTAssertEqual(AXAppSelection.resolve(query: "Helper", candidates: candidates), .ambiguous(2))
        XCTAssertEqual(
            AXAppSelection.resolve(query: "com.example.helper", candidates: candidates),
            .ambiguous(2)
        )
    }

    func testSamePIDIsDeduplicated() {
        let duplicated = [
            AXAppCandidate(pid: 7, name: "App", displayName: "App", bundleID: "com.example.app"),
            AXAppCandidate(pid: 7, name: "App", displayName: "App Two", bundleID: "com.example.app")
        ]
        let result = AXAppSelection.resolve(query: "app", candidates: duplicated)
        XCTAssertEqual(result, .found(AXResolvedApp(pid: 7, name: "App", bundleID: "com.example.app")))
    }

    func testNameFallsBackToDisplayNameOrQuery() {
        let candidate = AXAppCandidate(pid: 5, name: "", displayName: "Display", bundleID: nil)
        XCTAssertEqual(
            AXAppSelection.resolve(query: "display", candidates: [candidate]),
            .found(AXResolvedApp(pid: 5, name: "Display", bundleID: nil))
        )
    }

    func testTextCleaningIsSingleLineBoundedAndDeterministic() {
        XCTAssertEqual(AXText.clean("  a\nb\r\nc\td  ", limit: 50), "a b c d")
        XCTAssertEqual(AXText.clean("a\u{0001}b\u{007F}c", limit: 50), "abc")
        let long = AXText.clean(String(repeating: "x", count: 250), limit: 200)
        XCTAssertEqual(long.count, 201)
        XCTAssertTrue(long.hasSuffix("…"))
        XCTAssertEqual(AXText.clean("abc", limit: 0), "")
        XCTAssertEqual(AXText.clean("abc", limit: 3), "abc")
    }

    func testRoleHelpers() {
        XCTAssertEqual(AXRole.humanize("AXTextField"), "text field")
        XCTAssertEqual(AXRole.humanize("AXButton"), "button")
        XCTAssertEqual(AXRole.humanize("AXUIElement"), "u i element")
        XCTAssertEqual(AXRole.humanize(""), "element")
        XCTAssertTrue(AXRole.isEditable("AXTextField"))
        XCTAssertTrue(AXRole.isEditable("AXTextField", subrole: "AXSearchField"))
        XCTAssertFalse(AXRole.isEditable("AXButton"))
        XCTAssertEqual(AXRole.layer(for: "AXMenu"), "menu")
        XCTAssertEqual(AXRole.layer(for: "AXPopover"), "popover")
        XCTAssertEqual(AXRole.layer(for: "AXDialog"), "dialog")
        XCTAssertNil(AXRole.layer(for: "AXButton"))
        XCTAssertTrue(AXRole.isDialog("AXAlert"))
        XCTAssertTrue(AXRole.isWindow("AXWindow"))
    }
}
