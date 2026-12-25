import CoreGraphics
import Foundation

/// Frame-level SecureFieldMask contract (scope B-04/B-05, SD-27).
/// The probe runs before capturing/encoding a frame and decides whether the
/// frame is safe to emit, needs focused secure bounds masked black, or must be
/// withheld entirely (fail-closed).
public enum SecureMaskDecision: Equatable, Sendable {
    case clear
    case mask([CGRect])
    case withhold(String)

    public var withheldReason: String? {
        if case .withhold(let reason) = self { return reason }
        return nil
    }
}

public enum SecureCaptureKind: String, Equatable, Sendable {
    case window
    case display
    case region
}

public struct SecureMaskRequest: Equatable, Sendable {
    /// Target app pid when known (window/screenshot). Display/region captures
    /// leave this nil so the probe resolves the frontmost app.
    public let targetPID: pid_t?
    public let kind: SecureCaptureKind

    public init(targetPID: pid_t?, kind: SecureCaptureKind) {
        self.targetPID = targetPID
        self.kind = kind
    }
}

/// Injectable secure-field probe. Implementations must fail closed: if secure
/// status or focused secure bounds cannot be determined, return `.withhold`.
/// Background scanning of other windows/apps is best-effort only and is not a
/// security proof.
public protocol SecureMaskProbe {
    func evaluate(_ request: SecureMaskRequest) -> SecureMaskDecision
}

public enum SecureMaskFailure {
    public static let messagePrefix = "secure_frame_withheld: "

    public static func denied(_ reason: String) -> HelperOpError {
        .denied(messagePrefix + HelperText.sanitize(reason, limit: 180))
    }
}
