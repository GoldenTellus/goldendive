import Foundation
@testable import GoldendiveNativeCore

func controlsTree() -> AXNode {
    AXNode(
        identity: 1, role: "AXWindow", title: "Main",
        frame: AXFrame(x: 0, y: 0, width: 1000, height: 800),
        children: [
            AXNode(
                identity: 2, role: "AXButton", title: "Save",
                frame: AXFrame(x: 10, y: 10, width: 60, height: 24)
            ),
            AXNode(
                identity: 3, role: "AXButton", title: "Delete",
                frame: AXFrame(x: 80, y: 10, width: 60, height: 24)
            ),
            AXNode(
                identity: 4, role: "AXSecureTextField", title: "Password",
                frame: AXFrame(x: 10, y: 200, width: 100, height: 24),
                children: [
                    AXNode(identity: 5, role: "AXStaticText", title: "secret child")
                ]
            ),
            AXNode(
                identity: 6, role: "AXTextField", title: "Name",
                frame: AXFrame(x: 10, y: 100, width: 100, height: 24)
            ),
            AXNode(
                identity: 7, role: "AXButton", title: "Cancel",
                frame: AXFrame(x: 10, y: 300, width: 60, height: 24)
            ),
            AXNode(
                identity: 8, role: "AXButton", title: "Hidden",
                frame: AXFrame(x: 10, y: 400, width: 0, height: 24)
            ),
            AXNode(
                identity: 9, role: "AXTable", title: "Items",
                frame: AXFrame(x: 10, y: 450, width: 300, height: 120),
                children: [
                    AXNode(identity: 10, role: "AXRow", children: [
                        AXNode(identity: 11, role: "AXCell", title: "Name"),
                        AXNode(identity: 12, role: "AXCell", title: "Status")
                    ]),
                    AXNode(identity: 13, role: "AXRow", children: [
                        AXNode(identity: 14, role: "AXCell", title: "Alpha"),
                        AXNode(identity: 15, role: "AXCell", title: "Ready")
                    ])
                ]
            )
        ]
    )
}

func controlsFixture(
    tree: AXNode = controlsTree(),
    reader: AXTreeReading? = nil,
    clock: FakeClock = FakeClock(),
    authCards: AXAuthCardRegistry = AXAuthCardRegistry(),
    accessibility: Bool = true
) -> (
    HelperSession, FakeClock, MapAXResolver, AXAuthCardRegistry
) {
    let resolver = MapAXResolver()
    let resolved = AXResolvedApp(
        pid: 123, name: "Demo App", bundleID: "com.example.demo"
    )
    resolver.results["Demo App"] = .found(resolved)
    let apps = StubRunningApps()
    apps.resolutions["Demo App"] = .found(resolved)
    let reading = reader ?? StubAXReader(.success(AXReadResult(
        root: tree,
        windowTitle: "Main",
        windowFrame: AXFrame(x: 0, y: 0, width: 1000, height: 800)
    )))
    let service = AXQueryService(
        resolver: resolver, reader: reading,
        directoryBackend: FakeAXDirectoryBackend(),
        localPathProbe: StubLocalPathProbe(),
        authCards: authCards,
        controlsState: AXControlsState(now: { clock.read() })
    )
    let session = opTestSession(
        apps: apps, axService: service, accessibility: accessibility
    )
    return (session, clock, resolver, authCards)
}

func controlsReply(_ session: inout HelperSession, _ line: String) -> [String: Any] {
    jsonObject(outcomeReply(handleLine(&session, line))!)
}

func candidate(_ reply: [String: Any], named name: String) -> [String: Any]? {
    let candidates = reply["candidates"] as? [[String: Any]] ?? []
    return candidates.first { ($0["title"] as? String) == name }
}
