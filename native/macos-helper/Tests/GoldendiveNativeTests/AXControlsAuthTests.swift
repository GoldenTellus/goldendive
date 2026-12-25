import XCTest
@testable import GoldendiveNativeCore

final class AXControlsAuthTests: XCTestCase {
    func testDangerousSelectionRequiresRegisteredSingleUseCard() throws {
        let clock = FakeClock()
        var (session, _, _, authCards) = controlsFixture(clock: clock)
        let first = controlsReply(
            &session, #"{"id":1,"op":"ax.controls","app":"Demo App"}"#
        )
        let delete = candidate(first, named: "Delete") ?? [:]
        let pick = delete["pick_id"] as? String ?? ""
        let ordinal = delete["ordinal"] as? Int ?? 0
        XCTAssertEqual(ordinal, 2)

        let ordinalOnly = controlsReply(
            &session, #"{"id":2,"op":"ax.controls","ordinal":2}"#
        )
        XCTAssertEqual(ordinalOnly["code"] as? String, "denied")
        let message = ordinalOnly["error"] as? String ?? ""
        XCTAssertTrue(message.contains("auth_card_required"))
        XCTAssertTrue(message.contains("not authorization"))
        let replayTurn = controlsReply(
            &session, #"{"id":3,"op":"ax.controls","choice":"\#(pick)"}"#
        )
        XCTAssertEqual(replayTurn["code"] as? String, "stale")

        let second = controlsReply(
            &session, #"{"id":4,"op":"ax.controls","app":"Demo App"}"#
        )
        let pick2 = candidate(second, named: "Delete")?["pick_id"] as? String ?? ""
        XCTAssertNotEqual(pick2, pick)
        let claim = controlsReply(
            &session,
            #"{"id":5,"op":"ax.controls","choice":"\#(pick2)","authorized":true,"authorization":"allow","confirm":true}"#
        )
        XCTAssertEqual(claim["code"] as? String, "denied")
        XCTAssertTrue((claim["error"] as? String)?.contains("not authorization") == true)

        let third = controlsReply(
            &session, #"{"id":6,"op":"ax.controls","app":"Demo App"}"#
        )
        let pick3 = candidate(third, named: "Delete")?["pick_id"] as? String ?? ""
        let now = clock.now
        let card = AXAuthorizationCard(
            cardID: "sel-card-1", intent: .delete, target: pick3,
            finalTranscript: "允许本次。", microphoneEvidence: "mic-ev-9",
            sentenceEnding: true, isFinal: true,
            createdAt: now, expiresAt: now.addingTimeInterval(60)
        )
        XCTAssertNoThrow(try authCards.register(card))
        let allowed = controlsReply(
            &session,
            #"{"id":7,"op":"ax.controls","choice":"\#(pick3)","auth_card_id":"sel-card-1"}"#
        )
        XCTAssertTrue(isJSONBool(allowed["selected"], true))
        XCTAssertTrue(isJSONBool(allowed["authorization_card_used"], true))
        XCTAssertEqual(allowed["dangerous"] as? String, "delete")
        XCTAssertTrue(isJSONBool(allowed["requery_required"], true))
        XCTAssertTrue(isJSONBool(allowed["selection_is_authorization"], false))
        let encoded = String(data: try JSONSerialization.data(
            withJSONObject: allowed, options: []
        ), encoding: .utf8) ?? ""
        XCTAssertFalse(encoded.contains("允许本次"))
        XCTAssertFalse(encoded.contains("mic-ev-9"))

        let fourth = controlsReply(
            &session, #"{"id":8,"op":"ax.controls","app":"Demo App"}"#
        )
        let pick4 = candidate(fourth, named: "Delete")?["pick_id"] as? String ?? ""
        let reusedCard = controlsReply(
            &session,
            #"{"id":9,"op":"ax.controls","choice":"\#(pick4)","auth_card_id":"sel-card-1"}"#
        )
        XCTAssertEqual(reusedCard["code"] as? String, "denied")
        XCTAssertTrue((reusedCard["error"] as? String)?.contains("auth_card_reused") == true)
    }
}
