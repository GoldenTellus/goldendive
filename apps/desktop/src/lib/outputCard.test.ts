import { describe, expect, it } from "vitest";
import {
  OUTPUT_CARD_DEFAULT_SECONDS,
  OUTPUT_CARD_MAX_SECONDS,
  OUTPUT_CARD_MIN_SECONDS,
  OUTPUT_PERSISTENT_REASONS,
  clampOutputCardSeconds,
  createOutputCard,
  isOutputPersistent,
  outputCardSeconds,
  resetOutputCard,
  setOutputHeld,
  setOutputHover,
  setOutputPersistent,
  setOutputPinned,
  tickOutputCard,
} from "./outputCard";

describe("output card duration and clamping", () => {
  it("defaults to 20s and clamps to 2–60s", () => {
    expect(OUTPUT_CARD_DEFAULT_SECONDS).toBe(20);
    expect(OUTPUT_CARD_MIN_SECONDS).toBe(2);
    expect(OUTPUT_CARD_MAX_SECONDS).toBe(60);
    expect(clampOutputCardSeconds(20)).toBe(20);
    expect(clampOutputCardSeconds(0)).toBe(2);
    expect(clampOutputCardSeconds(61)).toBe(60);
    expect(clampOutputCardSeconds(Number.NaN)).toBe(20);
    expect(createOutputCard().totalMs).toBe(20_000);
    expect(createOutputCard({ seconds: 5 }).totalMs).toBe(5000);
  });

  it("fades out when the countdown reaches zero", () => {
    let card = createOutputCard({ seconds: 3 });
    expect(outputCardSeconds(card)).toBe(3);
    card = tickOutputCard(card, 2000);
    expect(card.visible).toBe(true);
    expect(card.remainingMs).toBe(1000);
    card = tickOutputCard(card, 1000);
    expect(card.visible).toBe(false);
    expect(card.dismissed).toBe(true);
    expect(tickOutputCard(card, 5000)).toBe(card);
    expect(resetOutputCard(card).remainingMs).toBe(3000);
  });
});

describe("hover pause and leave resets from full", () => {
  it("pauses while hovered and resets to full duration on leave", () => {
    let card = createOutputCard({ seconds: 20 });
    card = tickOutputCard(card, 7000);
    expect(card.remainingMs).toBe(13_000);

    card = setOutputHover(card, true);
    expect(card.hovered).toBe(true);
    card = tickOutputCard(card, 60_000);
    expect(card.remainingMs).toBe(13_000);
    expect(card.visible).toBe(true);

    card = setOutputHover(card, false);
    expect(card.hovered).toBe(false);
    expect(card.remainingMs).toBe(20_000);
    const unchanged = setOutputHover(card, false);
    expect(unchanged.remainingMs).toBe(20_000);
  });
});

describe("held, pinned and persistent actions never fade", () => {
  it("held card stays visible indefinitely and resumes after release", () => {
    let card = setOutputHeld(createOutputCard({ seconds: 5 }), true);
    expect(isOutputPersistent(card)).toBe(true);
    card = tickOutputCard(card, 60_000);
    expect(card.visible).toBe(true);
    expect(card.remainingMs).toBe(5000);
    card = setOutputHeld(card, false);
    card = tickOutputCard(card, 5000);
    expect(card.visible).toBe(false);
  });

  it("pinned card stays visible indefinitely", () => {
    let card = setOutputPinned(createOutputCard({ seconds: 5 }), true);
    card = tickOutputCard(card, 60_000);
    expect(card.visible).toBe(true);
    expect(card.pinned).toBe(true);
  });

  it("sign-in/allow/transcript/key/queued reasons do not fade", () => {
    expect(OUTPUT_PERSISTENT_REASONS).toEqual(["signIn", "allow", "transcript", "key", "queued"]);
    for (const reason of OUTPUT_PERSISTENT_REASONS) {
      let card = setOutputPersistent(createOutputCard({ seconds: 2 }), reason);
      card = tickOutputCard(card, 60_000);
      expect(card.visible).toBe(true);
      expect(card.persistent).toBe(reason);
      card = setOutputPersistent(card, null);
      card = tickOutputCard(card, 2000);
      expect(card.visible).toBe(false);
    }
  });
});
