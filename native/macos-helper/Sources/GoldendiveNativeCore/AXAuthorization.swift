import Foundation

/// Dangerous actions (scope SD-19 / C-02): consume and delete never rely on a
/// selection ordinal. They require a single-use authorization card minted by a
/// trusted server/host from microphone evidence + sentence-ending + final
/// transcript. The helper only accepts cards registered in-process (never a
/// model-supplied boolean or ordinal) and consumes them atomically.
public enum AXDangerousIntent: String, Equatable, Sendable {
    case consume
    case delete
}

public enum AXDangerousIntentDetector {
    private static let deleteKeywords = [
        "delete", "remove", "trash", "erase", "wipe", "destructive",
        "删除", "移除", "清空", "抹掉", "清除", "回收站"
    ]
    private static let consumeKeywords = [
        "consume", "redeem", "spend", "purchase", "buy", "pay",
        "消耗", "兑换", "购买", "支付", "下单", "确认扣款"
    ]

    public static func detect(
        title: String?, label: String?, role: String? = nil
    ) -> AXDangerousIntent? {
        let text = [title, label].compactMap { $0 }.joined(separator: " ").lowercased()
        guard !text.isEmpty else { return nil }
        if deleteKeywords.contains(where: { text.contains($0) }) { return .delete }
        if consumeKeywords.contains(where: { text.contains($0) }) { return .consume }
        return nil
    }
}

/// Evidence-bearing authorization card. Construction is public for the trusted
/// host/server hook, but `AXAuthCardRegistry.register` re-validates every
/// invariant fail-closed.
public struct AXAuthorizationCard: Equatable, Sendable {
    public let cardID: String
    public let intent: AXDangerousIntent
    public let target: String
    public let finalTranscript: String
    public let microphoneEvidence: String
    public let sentenceEnding: Bool
    public let isFinal: Bool
    public let createdAt: Date
    public let expiresAt: Date
    public let singleUse: Bool

    public init(
        cardID: String,
        intent: AXDangerousIntent,
        target: String,
        finalTranscript: String,
        microphoneEvidence: String,
        sentenceEnding: Bool,
        isFinal: Bool,
        createdAt: Date = Date(),
        expiresAt: Date,
        singleUse: Bool = true
    ) {
        self.cardID = cardID
        self.intent = intent
        self.target = target
        self.finalTranscript = finalTranscript
        self.microphoneEvidence = microphoneEvidence
        self.sentenceEnding = sentenceEnding
        self.isFinal = isFinal
        self.createdAt = createdAt
        self.expiresAt = expiresAt
        self.singleUse = singleUse
    }
}

public enum AXAuthorizationPolicy {
    private static let terminators: Set<Character> = [".", "!", "?", "。", "！", "？"]

    public static func hasSentenceEnding(_ transcript: String) -> Bool {
        let trimmed = transcript.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let last = trimmed.last else { return false }
        return terminators.contains(last)
    }

    /// Validates the raw evidence requirements before a card is minted or used.
    public static func validateEvidence(
        transcript: String,
        isFinal: Bool,
        microphoneEvidence: String,
        sentenceEnding: Bool
    ) throws {
        let trimmed = transcript.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            throw HelperOpError.denied("auth_card_required: final transcript is empty")
        }
        guard isFinal else {
            throw HelperOpError.denied("auth_card_required: transcript is not final")
        }
        guard sentenceEnding, hasSentenceEnding(trimmed) else {
            throw HelperOpError.denied(
                "auth_card_required: confirmation requires a sentence-ending final transcript"
            )
        }
        let evidence = microphoneEvidence.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !evidence.isEmpty else {
            throw HelperOpError.denied(
                "auth_card_required: microphone evidence is required"
            )
        }
    }
}
