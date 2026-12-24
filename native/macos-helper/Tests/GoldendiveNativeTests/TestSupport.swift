import Foundation
@testable import GoldendiveNativeCore

struct StubPermissions: PermissionProbing {
    let status: PermissionStatus
    func current() -> PermissionStatus { status }
}

func makeSession(
    token: String? = nil,
    accessibility: Bool = true,
    screenRecording: Bool = false,
    pid: Int = 4242,
    version: String = "test-version",
    axService: AXQueryService = AXQueryService()
) -> HelperSession {
    HelperSession(
        pid: pid,
        version: version,
        auth: HelperAuth(token: token),
        permissions: StubPermissions(
            status: PermissionStatus(accessibility: accessibility, screenRecording: screenRecording)
        ),
        axService: axService
    )
}

func handleLine(_ session: inout HelperSession, _ line: String) -> SessionOutcome? {
    session.handleLine(Data(line.utf8))
}

func outcomeReply(_ outcome: SessionOutcome?) -> Reply? {
    outcome?.enclosedReply
}

func jsonObject(_ reply: Reply) -> [String: Any] {
    let data = reply.encodedLine()
    return (try! JSONSerialization.jsonObject(with: data, options: [])) as! [String: Any]
}

func isJSONBool(_ value: Any?, _ expected: Bool) -> Bool {
    guard let value else { return false }
    guard CFGetTypeID(value as CFTypeRef) == CFBooleanGetTypeID() else { return false }
    return (value as? NSNumber)?.boolValue == expected
}

func numberInt(_ value: Any?) -> Int? {
    guard let value, CFGetTypeID(value as CFTypeRef) != CFBooleanGetTypeID() else { return nil }
    return (value as? NSNumber)?.intValue
}
