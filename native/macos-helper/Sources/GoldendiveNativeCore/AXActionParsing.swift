import Foundation

extension AXLiveOps {
    public struct ParsedIndex {
        public let captureID: String?
        public let token: String?
        public let index: Int?
    }

    public static func parseIndexFields(
        _ fields: [String: Any], requireTarget: Bool
    ) throws -> ParsedIndex {
        var captureID: String?
        if let rawCapture = fields["capture_id"] {
            guard let value = rawCapture as? String, !value.isEmpty else {
                throw HelperOpError.invalidArgs("capture_id must be a non-empty string")
            }
            captureID = value
        }
        var token: String?
        if let rawToken = fields["token"] {
            guard let value = rawToken as? String, !value.isEmpty else {
                throw HelperOpError.invalidArgs("token must be a non-empty string")
            }
            token = value
        }
        var index: Int?
        if let rawIndex = fields["index"] {
            if let value = JSONSupport.int(rawIndex) {
                guard value >= 1 else { throw HelperOpError.invalidArgs("index must be >= 1") }
                index = value
            } else if let string = rawIndex as? String, AXCaptureToken.parse(string) != nil {
                token = string
            } else {
                throw HelperOpError.invalidArgs("index must be a positive integer or token")
            }
        }
        if let rawTarget = fields["target"] {
            if let value = JSONSupport.int(rawTarget) {
                guard value >= 1 else {
                    throw HelperOpError.invalidArgs("target index must be >= 1")
                }
                if let existing = index, existing != value {
                    throw HelperOpError.invalidArgs("index and target disagree")
                }
                index = value
            } else if let string = rawTarget as? String, AXCaptureToken.parse(string) != nil {
                if let existing = token, existing != string {
                    throw HelperOpError.invalidArgs("token and target disagree")
                }
                token = string
            } else {
                throw HelperOpError.invalidArgs("target must be an element index or capture token")
            }
        }
        if requireTarget, index == nil, token == nil {
            throw HelperOpError.invalidArgs("element index or token is required")
        }
        return ParsedIndex(captureID: captureID, token: token, index: index)
    }

    static func parseWant(_ raw: Any?) throws -> (id: String?, text: String?) {
        guard let object = raw as? [String: Any] else {
            throw HelperOpError.invalidArgs("want must be an object with id or text")
        }
        var id: String?
        var text: String?
        if let rawID = object["id"] {
            guard let value = rawID as? String else {
                throw HelperOpError.invalidArgs("want.id must be a string")
            }
            id = value.isEmpty ? nil : value
        }
        if let rawText = object["text"] {
            guard let value = rawText as? String else {
                throw HelperOpError.invalidArgs("want.text must be a string")
            }
            text = value.isEmpty ? nil : value
        }
        guard id != nil || text != nil else {
            throw HelperOpError.invalidArgs("want requires id or text")
        }
        return (id, text)
    }

}
