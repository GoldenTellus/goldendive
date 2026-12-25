import ApplicationServices
import CoreGraphics
import Foundation
@testable import GoldendiveNativeCore

final class StubRunningApps: RunningApps {
    var resolutions: [String: AXAppResolution] = [:]
    var frontmostApp: AppInfo?
    var infos: [pid_t: AppInfo] = [:]

    func resolve(query: String) -> AXAppResolution {
        resolutions[query] ?? .notFound
    }

    func frontmost() -> AppInfo? { frontmostApp }

    func info(pid: pid_t) -> AppInfo? { infos[pid] }
}

final class StubWindowListing: WindowListing {
    var all: [WindowInfo] = []
    var mainOverrides: [pid_t: WindowInfo] = [:]

    func windows(onScreenOnly: Bool) -> [WindowInfo] {
        all.filter { !onScreenOnly || $0.onscreen }
    }

    func window(id: UInt32) -> WindowInfo? {
        all.first { $0.id == id }
            ?? mainOverrides.values.first { $0.id == id }
    }

    func mainWindow(pid: pid_t, appHint: String?) -> WindowInfo? {
        if let override = mainOverrides[pid] { return override }
        return all.first { $0.pid == pid && $0.layer == 0 && $0.frame.width > 50 && $0.frame.height > 50 }
    }
}

final class StubAppTerminator: AppTerminator {
    var running: Set<pid_t> = []
    var acceptsTerminate = true
    var terminateRemoves = true
    var pauseCount = 0
    var terminateCalls: [pid_t] = []

    func requestTerminate(pid: pid_t) -> Bool {
        terminateCalls.append(pid)
        guard acceptsTerminate else { return false }
        if terminateRemoves { running.remove(pid) }
        return true
    }

    func isRunning(pid: pid_t) -> Bool { running.contains(pid) }

    func pause(milliseconds: Int) { pauseCount += 1 }
}

final class StubSessionProbe: SessionProbing {
    var status: SessionStatus

    init(status: SessionStatus = SessionStatus(block: nil)) {
        self.status = status
    }

    func current() -> SessionStatus { status }
}

final class StubDisplayCatalog: DisplayCatalog {
    var all: [DisplayInfo] = []

    func displays() -> [DisplayInfo] { all }

    func display(id: UInt32) -> DisplayInfo? { all.first { $0.id == id } }

    func mainDisplay() -> DisplayInfo? {
        all.first(where: \.main) ?? all.first
    }

    func displayContaining(_ rect: CGRect) -> DisplayInfo? {
        let center = CGPoint(x: rect.midX, y: rect.midY)
        return all.first { $0.bounds.contains(center) } ?? all.first
    }

    func scaleFactor(for frame: CGRect) -> Double {
        displayContaining(frame)?.scale ?? 1.0
    }

    static func display(
        id: UInt32, bounds: CGRect, scale: Double = 2, rotation: Double = 0,
        mirrorOf: UInt32? = nil, main: Bool = false, name: String = "Display"
    ) -> DisplayInfo {
        let pixelW = Int(bounds.width * scale)
        let pixelH = Int(bounds.height * scale)
        return DisplayInfo(
            id: id, uuid: "uuid-\(id)", name: name, bounds: bounds,
            pixelWidth: pixelW, pixelHeight: pixelH, scale: scale,
            rotation: rotation, mirrored: mirrorOf != nil, mirrorOf: mirrorOf,
            mirrorGroup: [id], main: main, builtin: false, online: true,
            active: true, asleep: false
        )
    }
}

func elementHandle() -> NSObject { NSObject() }

func makeElement(
    handle: NSObject = elementHandle(), role: String, subrole: String = "",
    identifier: String = "", title: String = "", label: String = "",
    placeholder: String = "", frame: AXFrame? = nil, actions: [String] = [],
    inMenuBar: Bool = false
) -> AXLiveElement {
    AXLiveElement(
        handle: handle, role: role, subrole: subrole, identifier: identifier,
        title: title, label: label, placeholder: placeholder,
        frame: frame, actions: actions, inMenuBar: inMenuBar
    )
}

final class FakeAXLiveBackend: AXLiveBackend {
    var elementsToReturn: [AXLiveElement] = []
    var focused: AXLiveElement?
    var parents: [ObjectIdentifier: AXLiveElement] = [:]
    var hitElement: AXLiveElement?
    var actionsByElement: [ObjectIdentifier: [String]] = [:]
    var performResult = true
    var performShouldThrowPermission = false
    var performCalls: [(action: String, key: ObjectIdentifier)] = []
    var setFocusedResult = true
    var setFocusedCalls: [ObjectIdentifier] = []
    var settable: [ObjectIdentifier: Set<String>] = [:]
    var values: [ObjectIdentifier: String] = [:]
    var selected: [ObjectIdentifier: String] = [:]
    var roleDescriptions: [ObjectIdentifier: String] = [:]
    var setSelectedHandler: ((AXLiveElement, String) -> Bool)?
    var setValueHandler: ((AXLiveElement, String) -> Bool)?
    var error: AXLiveError?

    static func key(_ element: AXLiveElement) -> ObjectIdentifier {
        ObjectIdentifier(element.handle as AnyObject)
    }

    func elements(pid: pid_t, limits: AXTreeLimits) throws -> [AXLiveElement] {
        if let error { throw error }
        return Array(elementsToReturn.prefix(limits.maxElements))
    }

    func focusedElement(pid: pid_t) throws -> AXLiveElement? {
        if let error { throw error }
        return focused
    }

    func parent(of element: AXLiveElement) -> AXLiveElement? {
        parents[FakeAXLiveBackend.key(element)]
    }

    func elementAtPosition(pid: pid_t, point: CGPoint) throws -> AXLiveElement? {
        if let error { throw error }
        return hitElement
    }

    func actions(of element: AXLiveElement) -> [String] {
        actionsByElement[FakeAXLiveBackend.key(element)] ?? element.actions
    }

    func perform(action: String, on element: AXLiveElement) throws -> Bool {
        if performShouldThrowPermission { throw AXLiveError.permission }
        performCalls.append((action, FakeAXLiveBackend.key(element)))
        return performResult
    }

    func setFocused(_ element: AXLiveElement) throws -> Bool {
        setFocusedCalls.append(FakeAXLiveBackend.key(element))
        return setFocusedResult
    }

    func isSettable(_ element: AXLiveElement, attribute: String) -> Bool {
        settable[FakeAXLiveBackend.key(element)]?.contains(attribute) ?? false
    }

    func setSelectedText(_ element: AXLiveElement, text: String) -> Bool {
        if let handler = setSelectedHandler { return handler(element, text) }
        let key = FakeAXLiveBackend.key(element)
        guard settable[key]?.contains(kAXSelectedTextAttribute) == true else { return false }
        selected[key] = text
        if let value = values[key] { values[key] = value + text }
        return true
    }

    func setValue(_ element: AXLiveElement, text: String) -> Bool {
        if let handler = setValueHandler { return handler(element, text) }
        let key = FakeAXLiveBackend.key(element)
        guard settable[key]?.contains(kAXValueAttribute) == true else { return false }
        values[key] = text
        return true
    }

    func readValue(_ element: AXLiveElement) -> String? {
        values[FakeAXLiveBackend.key(element)]
    }

    func readSelectedText(_ element: AXLiveElement) -> String? {
        selected[FakeAXLiveBackend.key(element)]
    }

    func roleDescription(_ element: AXLiveElement) -> String {
        roleDescriptions[FakeAXLiveBackend.key(element)] ?? ""
    }
}

final class FakeInputBackend: InputBackend {
    var mouseSteps: [PlannedMouseStep] = []
    var keyBatches: [[InputKeyStroke]] = []
    var scrollTicks: [(tick: ScrollTick, point: CGPoint)] = []
    var pauseCalls: [Int] = []
    var frontmost: pid_t?
    var snapshots: [pid_t: FocusWindowSnapshot] = [:]
    var secureInputEnabled = false
    var activateCalls: [pid_t] = []
    var mouseSupported = true
    var keysSupported = true
    var scrollSupported = true
    var onPostKeys: (() -> Void)?
    var onPostMouse: (() -> Void)?

    func postMouseStep(_ step: PlannedMouseStep, context: InputExecutionContext) -> Bool {
        mouseSteps.append(step)
        onPostMouse?()
        return mouseSupported
    }

    func postKeys(_ strokes: [InputKeyStroke], context: InputExecutionContext) -> Bool {
        keyBatches.append(strokes)
        onPostKeys?()
        return keysSupported
    }

    func postScroll(_ tick: ScrollTick, at point: CGPoint, context: InputExecutionContext) -> Bool {
        scrollTicks.append((tick, point))
        return scrollSupported
    }

    func frontmostPID() -> pid_t? { frontmost }

    func activate(pid: pid_t) -> Bool {
        activateCalls.append(pid)
        frontmost = pid
        return true
    }

    func windowSnapshot(pid: pid_t) -> FocusWindowSnapshot {
        snapshots[pid] ?? FocusWindowSnapshot(normalIDs: [], panelIDs: [])
    }

    func secureEventInputEnabled() -> Bool { secureInputEnabled }

    func pause(milliseconds: Int) { pauseCalls.append(milliseconds) }
}

final class FakeCaptureBackend: ScreenCaptureBackend {
    struct WindowCall {
        let windowID: UInt32
        let frame: CGRect
        let scale: Double
        let options: CaptureRequestOptions
    }
    struct DisplayCall {
        let displayID: UInt32
        let bounds: CGRect
        let region: CGRect?
        let pixelWidth: Int
        let pixelHeight: Int
        let options: CaptureRequestOptions
    }

    var windowCalls: [WindowCall] = []
    var displayCalls: [DisplayCall] = []
    var error: CaptureError?
    var ocrLines: [OCRLine] = []
    private(set) var lastImage: CGImage?

    var lastEncodedPNG: Data? {
        guard let lastImage else { return nil }
        return try? CaptureCodec.encodeImage(lastImage, format: .png, quality: 0.75)
    }

    func captureWindow(
        windowID: UInt32, frame: CGRect, backingScale: Double,
        options: CaptureRequestOptions
    ) throws -> CapturedImage {
        if let error { throw error }
        windowCalls.append(WindowCall(
            windowID: windowID, frame: frame, scale: backingScale, options: options
        ))
        let native = CGSize(width: frame.width * backingScale, height: frame.height * backingScale)
        let size = CaptureGeometry.scaledSize(native: native, maxWidth: options.maxWidth)
        return make(width: Int(size.width), height: Int(size.height))
    }

    func captureDisplay(
        displayID: UInt32, bounds: CGRect, pixelWidth: Int, pixelHeight: Int,
        options: CaptureRequestOptions
    ) throws -> CapturedImage {
        if let error { throw error }
        displayCalls.append(DisplayCall(
            displayID: displayID, bounds: bounds, region: nil,
            pixelWidth: pixelWidth, pixelHeight: pixelHeight, options: options
        ))
        let size = CaptureGeometry.scaledSize(
            native: CGSize(width: pixelWidth, height: pixelHeight), maxWidth: options.maxWidth
        )
        return make(width: Int(size.width), height: Int(size.height))
    }

    func captureRegion(
        displayID: UInt32, bounds: CGRect, region: CGRect,
        pixelWidth: Int, pixelHeight: Int, options: CaptureRequestOptions
    ) throws -> CapturedImage {
        if let error { throw error }
        displayCalls.append(DisplayCall(
            displayID: displayID, bounds: bounds, region: region,
            pixelWidth: pixelWidth, pixelHeight: pixelHeight, options: options
        ))
        let sx = bounds.width > 0 ? Double(pixelWidth) / Double(bounds.width) : 1
        let sy = bounds.height > 0 ? Double(pixelHeight) / Double(bounds.height) : 1
        let native = CGSize(width: region.width * sx, height: region.height * sy)
        let size = CaptureGeometry.scaledSize(native: native, maxWidth: options.maxWidth)
        return make(width: Int(size.width), height: Int(size.height))
    }

    private func make(width: Int, height: Int) -> CapturedImage {
        let image = makeTestImage(width: max(1, width), height: max(1, height))
        lastImage = image
        return CapturedImage(image: image)
    }
}

func opTestSession(
    apps: StubRunningApps = StubRunningApps(),
    windows: StubWindowListing = StubWindowListing(),
    terminator: StubAppTerminator = StubAppTerminator(),
    axLive: FakeAXLiveBackend = FakeAXLiveBackend(),
    inputBackend: FakeInputBackend = FakeInputBackend(),
    captureBackend: FakeCaptureBackend = FakeCaptureBackend(),
    displays: StubDisplayCatalog = StubDisplayCatalog(),
    sessionProbe: StubSessionProbe = StubSessionProbe(),
    axService: AXQueryService = AXQueryService(),
    audio: AudioService? = nil,
    accessibility: Bool = true,
    screenRecording: Bool = true,
    openBackend: OpenBackend = StubOpenBackend(),
    appLocator: AppLocator = StubAppLocator(),
    token: String? = nil,
    maskProbe: SecureMaskProbe? = nil,
    ocr: OCRRecognizing? = nil
) -> HelperSession {
    let appOps = AppOps(apps: apps, windows: windows, terminator: terminator, selfPID: 4242)
    let input = InputService(
        apps: apps, windows: windows, captures: axService.captures, live: axLive,
        backend: inputBackend, session: sessionProbe
    )
    let capture = CaptureService(
        displays: displays, windows: windows, apps: apps, backend: captureBackend,
        maskProbe: maskProbe ?? StubSecureMaskProbe(),
        ocr: ocr ?? ClosureOCRRecognizer { _ in captureBackend.ocrLines }
    )
    return HelperSession(
        pid: 4242, version: "test-version", auth: HelperAuth(token: token),
        permissions: StubPermissions(
            status: PermissionStatus(accessibility: accessibility, screenRecording: screenRecording)
        ),
        axService: axService, apps: apps, appOps: appOps, axLive: axLive,
        input: input, capture: capture, audio: audio, session: sessionProbe,
        openBackend: openBackend, appLocator: appLocator
    )
}
