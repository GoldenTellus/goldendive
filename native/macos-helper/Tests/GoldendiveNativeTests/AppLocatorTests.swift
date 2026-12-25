import Foundation
import XCTest
@testable import GoldendiveNativeCore

final class AppLocatorTests: XCTestCase {
    private var root: URL!
    private let fileManager = FileManager.default

    override func setUpWithError() throws {
        root = fileManager.temporaryDirectory
            .appendingPathComponent("gd-app-locator-\(UUID().uuidString)")
        try fileManager.createDirectory(at: root, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        if let root { try? fileManager.removeItem(at: root) }
    }

    @discardableResult
    private func makeApp(
        at relativePath: String,
        name: String? = nil,
        displayName: String? = nil,
        executable: String? = nil,
        bundleID: String? = nil
    ) throws -> URL {
        let url = root.appendingPathComponent(relativePath)
        let contents = url.appendingPathComponent("Contents")
        try fileManager.createDirectory(at: contents, withIntermediateDirectories: true)
        var info: [String: Any] = [
            "CFBundlePackageType": "APPL",
            "CFBundleName": name ?? url.deletingPathExtension().lastPathComponent
        ]
        if let displayName { info["CFBundleDisplayName"] = displayName }
        if let executable { info["CFBundleExecutable"] = executable }
        if let bundleID { info["CFBundleIdentifier"] = bundleID }
        let data = try PropertyListSerialization.data(
            fromPropertyList: info, format: .xml, options: 0
        )
        try data.write(to: contents.appendingPathComponent("Info.plist"))
        return url
    }

    private func makeLocator(
        roots: [URL],
        bundleLookup: @escaping (String) -> URL? = { _ in nil }
    ) -> SystemAppLocator {
        SystemAppLocator(
            searchRoots: roots.map(\.path), bundleIDLookup: bundleLookup
        )
    }

    func testResolvesNonRunningAppByNameDisplayAndExecutableCaseInsensitively() throws {
        let applications = root.appendingPathComponent("Applications")
        let safari = try makeApp(
            at: "Applications/Safari.app",
            name: "Safari", displayName: "Safari", executable: "Safari",
            bundleID: "com.apple.Safari"
        )
        let wechat = try makeApp(
            at: "Applications/WeChat.app",
            name: "WeChatBundle", displayName: "WeChat", executable: "WeChatBin",
            bundleID: "com.example.wechat"
        )
        let terminal = try makeApp(
            at: "Applications/Utilities/Terminal.app",
            name: "Terminal", bundleID: "com.apple.Terminal"
        )
        let locator = makeLocator(roots: [applications])

        let byLowercase = locator.locate(query: "safari")
        XCTAssertEqual(byLowercase, .found(LocatedApp(
            name: "Safari", bundleID: "com.apple.Safari",
            path: safari.standardizedFileURL.path
        )))
        XCTAssertEqual(locator.locate(query: "Safari.app"), byLowercase)
        XCTAssertEqual(locator.locate(query: "WeChat"), .found(LocatedApp(
            name: "WeChat", bundleID: "com.example.wechat",
            path: wechat.standardizedFileURL.path
        )))
        XCTAssertEqual(locator.locate(query: "WeChatBundle"), .found(LocatedApp(
            name: "WeChat", bundleID: "com.example.wechat",
            path: wechat.standardizedFileURL.path
        )))
        XCTAssertEqual(locator.locate(query: "WeChatBin"), .found(LocatedApp(
            name: "WeChat", bundleID: "com.example.wechat",
            path: wechat.standardizedFileURL.path
        )))
        XCTAssertEqual(locator.locate(query: "terminal"), .found(LocatedApp(
            name: "Terminal", bundleID: "com.apple.Terminal",
            path: terminal.standardizedFileURL.path
        )))
        XCTAssertEqual(locator.locate(query: "Ghost"), .notFound)
    }

    func testNameSearchIncludesSymlinkedAppBundles() throws {
        let applications = root.appendingPathComponent("Applications")
        let target = try makeApp(
            at: "SystemApplications/Safari.app",
            name: "Safari", bundleID: "com.apple.Safari"
        )
        try fileManager.createDirectory(at: applications, withIntermediateDirectories: true)
        let link = applications.appendingPathComponent("Safari.app")
        try fileManager.createSymbolicLink(at: link, withDestinationURL: target)
        let locator = makeLocator(roots: [applications])

        XCTAssertEqual(locator.locate(query: "Safari"), .found(LocatedApp(
            name: "Safari", bundleID: "com.apple.Safari",
            path: link.standardizedFileURL.path
        )))
    }

    func testNameSearchStaysWithinTwoLevels() throws {
        let applications = root.appendingPathComponent("Applications")
        let terminal = try makeApp(
            at: "Applications/Utilities/Terminal.app", name: "Terminal"
        )
        try makeApp(at: "Applications/Group/Sub/Deep.app", name: "Deep")
        let locator = makeLocator(roots: [applications])

        XCTAssertEqual(locator.locate(query: "Terminal"), .found(LocatedApp(
            name: "Terminal", bundleID: nil,
            path: terminal.standardizedFileURL.path
        )))
        XCTAssertEqual(locator.locate(query: "Deep"), .notFound)
    }

    func testResolvesNonRunningAppByBundleID() throws {
        let applications = root.appendingPathComponent("Applications")
        let calculator = try makeApp(
            at: "Applications/Calculator.app", name: "Calculator",
            bundleID: "com.apple.calculator"
        )
        let locator = makeLocator(roots: [applications]) { identifier in
            identifier == "com.apple.calculator" ? calculator : nil
        }

        XCTAssertEqual(locator.locate(query: "com.apple.calculator"), .found(LocatedApp(
            name: "Calculator", bundleID: "com.apple.calculator",
            path: calculator.standardizedFileURL.path
        )))
        XCTAssertEqual(locator.locate(query: "com.apple.missing"), .notFound)
    }

    func testResolvesNonRunningAppByPathAndRejectsNonBundles() throws {
        let applications = root.appendingPathComponent("Applications")
        let notes = try makeApp(
            at: "Applications/Notes.app", name: "Notes",
            bundleID: "com.apple.Notes"
        )
        let locator = makeLocator(roots: [applications])

        XCTAssertEqual(locator.locate(query: notes.path), .found(LocatedApp(
            name: "Notes", bundleID: "com.apple.Notes",
            path: notes.standardizedFileURL.path
        )))
        let missing = root.appendingPathComponent("Applications/Missing.app").path
        XCTAssertEqual(locator.locate(query: missing), .notFound)

        let emptyBundle = root.appendingPathComponent("Applications/Empty.app")
        try fileManager.createDirectory(at: emptyBundle, withIntermediateDirectories: true)
        XCTAssertEqual(locator.locate(query: emptyBundle.path), .notFound)

        let folder = root.appendingPathComponent("Documents")
        try fileManager.createDirectory(at: folder, withIntermediateDirectories: true)
        XCTAssertEqual(locator.locate(query: folder.path), .notFound)
    }

    func testAmbiguousNameAcrossSearchRoots() throws {
        let applications = root.appendingPathComponent("Applications")
        let systemApplications = root.appendingPathComponent("SystemApplications")
        try makeApp(
            at: "Applications/Foo.app", name: "Foo",
            bundleID: "com.example.foo.one"
        )
        try makeApp(
            at: "SystemApplications/Utilities/Foo.app", name: "Foo",
            bundleID: "com.example.foo.two"
        )
        let locator = makeLocator(roots: [applications, systemApplications])

        XCTAssertEqual(locator.locate(query: "foo"), .ambiguous(2))
        XCTAssertEqual(locator.locate(query: "com.example.foo.one"), .notFound)
    }

    func testAppBundlePathsClassifyAsOpenAppTargets() throws {
        let notes = try makeApp(at: "Applications/Notes.app", name: "Notes")

        XCTAssertEqual(
            try OpenTarget.parse(notes.path),
            .app(query: notes.path)
        )
        XCTAssertEqual(
            try OpenTarget.parse("Safari.app"),
            .app(query: "Safari.app")
        )
        XCTAssertEqual(
            try OpenTarget.parse("/Applications/Missing.app"),
            .app(query: "/Applications/Missing.app")
        )

        let folder = root.appendingPathComponent("Documents")
        try fileManager.createDirectory(at: folder, withIntermediateDirectories: true)
        XCTAssertEqual(
            try OpenTarget.parse(folder.path),
            .filesystem(path: folder.path, kind: "folder")
        )
    }
}
