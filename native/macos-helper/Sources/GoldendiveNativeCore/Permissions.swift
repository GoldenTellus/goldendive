import ApplicationServices
import CoreGraphics
import Foundation

public struct PermissionStatus: Equatable {
    public let accessibility: Bool
    public let screenRecording: Bool

    public init(accessibility: Bool, screenRecording: Bool) {
        self.accessibility = accessibility
        self.screenRecording = screenRecording
    }
}

public protocol PermissionProbing {
    func current() -> PermissionStatus
}

/// Read-only TCC preflight checks. These calls do not prompt the user:
/// AXIsProcessTrusted() (no options) and CGPreflightScreenCaptureAccess() only query.
public struct SystemPermissionProbe: PermissionProbing {
    public init() {}

    public func current() -> PermissionStatus {
        PermissionStatus(
            accessibility: AXIsProcessTrusted(),
            screenRecording: CGPreflightScreenCaptureAccess()
        )
    }
}
