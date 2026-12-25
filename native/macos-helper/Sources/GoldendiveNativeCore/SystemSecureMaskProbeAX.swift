import ApplicationServices
import CoreGraphics
import Foundation

extension SystemSecureMaskProbe {
    func readGate(
        _ element: AnyObject
    ) -> Result<(role: String, subrole: String, identifier: String), ProbeStepError> {
        switch readGateString(element, kAXRoleAttribute, required: true) {
        case .success(let role):
            switch readGateString(element, kAXSubroleAttribute, required: false) {
            case .success(let subrole):
                switch readGateString(element, kAXIdentifierAttribute, required: false) {
                case .success(let identifier):
                    return .success((role, subrole, identifier))
                case .failure(let error):
                    return .failure(error)
                }
            case .failure(let error):
                return .failure(error)
            }
        case .failure(let error):
            return .failure(error)
        }
    }

    private func readGateString(
        _ element: AnyObject, _ name: String, required: Bool
    ) -> Result<String, ProbeStepError> {
        switch backend.readAttribute(element, name) {
        case .value(let value):
            guard let string = value as? String else {
                return .failure(.withhold(.withhold("\(name) is not a string")))
            }
            if required, string.isEmpty {
                return .failure(.withhold(.withhold("\(name) is empty")))
            }
            return .success(string)
        case .absent:
            if required {
                return .failure(.withhold(.withhold("\(name) is unavailable")))
            }
            return .success("")
        case .permission:
            return .failure(.withhold(.withhold("accessibility permission is not granted")))
        case .failure:
            return .failure(.withhold(.withhold("failed to read \(name)")))
        }
    }

    func readChildren(
        _ element: AnyObject, inWeb: Bool
    ) -> Result<[AnyObject], ProbeStepError> {
        switch backend.readAttribute(element, kAXChildrenAttribute) {
        case .absent:
            return .success([])
        case .permission:
            return .failure(.withhold(.withhold("accessibility permission is not granted")))
        case .failure:
            return .failure(.withhold(.withhold("failed to read element children")))
        case .value(let value):
            guard let raw = value as? [AnyObject] else {
                return .failure(.withhold(.withhold("children attribute is malformed")))
            }
            let children = raw.filter { backend.isElement($0) }
            if children.count > limits.maxChildrenPerList {
                return .failure(.withhold(.withhold(
                    inWeb ? "web/iframe element budget exceeded" : "element budget exceeded"
                )))
            }
            return .success(children)
        }
    }

    func readSecureBounds(
        _ element: AnyObject, inWeb: Bool
    ) -> Result<CGRect, ProbeStepError> {
        let position: AnyObject
        switch backend.readAttribute(element, kAXPositionAttribute) {
        case .value(let value): position = value
        case .absent, .failure:
            return .failure(.withhold(.withhold(boundsReason(inWeb))))
        case .permission:
            return .failure(.withhold(.withhold("accessibility permission is not granted")))
        }
        let size: AnyObject
        switch backend.readAttribute(element, kAXSizeAttribute) {
        case .value(let value): size = value
        case .absent, .failure:
            return .failure(.withhold(.withhold(boundsReason(inWeb))))
        case .permission:
            return .failure(.withhold(.withhold("accessibility permission is not granted")))
        }
        guard let frame = frameValue(position: position, size: size),
              frame.x.isFinite, frame.y.isFinite,
              frame.width.isFinite, frame.height.isFinite,
              frame.width > 0, frame.height > 0 else {
            return .failure(.withhold(.withhold(boundsReason(inWeb))))
        }
        return .success(CGRect(
            x: frame.x, y: frame.y, width: frame.width, height: frame.height
        ))
    }

    private func boundsReason(_ inWeb: Bool) -> String {
        inWeb ? "secure field bounds could not be determined in web/iframe"
            : "secure field bounds could not be determined"
    }

    static func isWebLike(role: String, subrole: String, identifier: String) -> Bool {
        let joined = "\(role) \(subrole) \(identifier)".lowercased()
        return joined.contains("webarea") || joined.contains("iframe")
            || joined.contains("web frame")
    }
}
