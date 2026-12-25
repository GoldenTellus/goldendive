import Foundation

/// In-process single-use authorization card registry. The production server
/// hook registers cards; no helper JSONL op can mint a card, and reset clears
/// pending (unused) cards. Consuming marks the card used atomically.
public final class AXAuthCardRegistry: @unchecked Sendable {
    private let lock = NSLock()
    private var cards: [String: AXAuthorizationCard] = [:]
    private var used: Set<String> = []
    private var order: [String] = []
    private let maxCards: Int

    public init(maxCards: Int = 64) {
        self.maxCards = max(2, maxCards)
    }

    /// Validates and registers a card minted by the trusted host/server.
    public func register(_ card: AXAuthorizationCard) throws {
        guard !card.cardID.isEmpty, card.cardID.count <= 80,
              !card.cardID.unicodeScalars.contains(where: {
                  CharacterSet.controlCharacters.contains($0)
              }) else {
            throw HelperOpError.invalidArgs("authorization card id is invalid")
        }
        guard !card.target.isEmpty else {
            throw HelperOpError.invalidArgs("authorization card target is required")
        }
        try AXAuthorizationPolicy.validateEvidence(
            transcript: card.finalTranscript,
            isFinal: card.isFinal,
            microphoneEvidence: card.microphoneEvidence,
            sentenceEnding: card.sentenceEnding
        )
        guard card.singleUse else {
            throw HelperOpError.invalidArgs("authorization cards must be single-use")
        }
        guard card.expiresAt > card.createdAt else {
            throw HelperOpError.invalidArgs("authorization card expiry must follow creation")
        }
        lock.lock()
        defer { lock.unlock() }
        guard cards[card.cardID] == nil, !used.contains(card.cardID) else {
            throw HelperOpError.denied("auth_card_required: card id already exists")
        }
        cards[card.cardID] = card
        order.append(card.cardID)
        while order.count > maxCards {
            let evicted = order.removeFirst()
            cards.removeValue(forKey: evicted)
        }
    }

    /// Atomically validates and consumes a single-use card for `intent`/`target`.
    public func consume(
        cardID: String?,
        intent: AXDangerousIntent,
        target: String,
        now: Date = Date()
    ) throws -> AXAuthorizationCard {
        guard let cardID, !cardID.isEmpty else {
            throw HelperOpError.denied(
                "auth_card_required: selection or ordinal is not authorization; "
                    + "consume/delete requires a single-use authorization card with "
                    + "microphone evidence, sentence-ending and final transcript"
            )
        }
        lock.lock()
        defer { lock.unlock() }
        if used.contains(cardID) {
            throw HelperOpError.denied("auth_card_reused: authorization card was already used")
        }
        guard let card = cards[cardID] else {
            throw HelperOpError.denied("auth_card_required: unknown authorization card")
        }
        guard now <= card.expiresAt else {
            cards.removeValue(forKey: cardID)
            order.removeAll { $0 == cardID }
            throw HelperOpError.denied("auth_card_expired: authorization card expired")
        }
        guard card.intent == intent else {
            throw HelperOpError.denied("auth_card_mismatch: authorization intent does not match")
        }
        guard card.target == target else {
            throw HelperOpError.denied("auth_card_mismatch: authorization target does not match")
        }
        try AXAuthorizationPolicy.validateEvidence(
            transcript: card.finalTranscript,
            isFinal: card.isFinal,
            microphoneEvidence: card.microphoneEvidence,
            sentenceEnding: card.sentenceEnding
        )
        used.insert(cardID)
        cards.removeValue(forKey: cardID)
        order.removeAll { $0 == cardID }
        return card
    }

    public func clearPending() {
        lock.lock()
        defer { lock.unlock() }
        cards.removeAll()
        order.removeAll()
    }

    public func pendingCount() -> Int {
        lock.lock()
        defer { lock.unlock() }
        return cards.count
    }

    public func reset() {
        lock.lock()
        defer { lock.unlock() }
        cards.removeAll()
        order.removeAll()
        used.removeAll()
    }
}
