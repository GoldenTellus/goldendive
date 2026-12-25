import { describe, expect, it } from "vitest";
import {
  API_CONFIRM_DEFAULT_SECONDS,
  APPROVAL_MIN_ELAPSED_MS,
  TASK_APPROVAL_DEFAULT_SECONDS,
  TASK_APPROVAL_MAX_SECONDS,
  TASK_APPROVAL_MIN_SECONDS,
  UI_CONFIRM_DEFAULT_SECONDS,
  UI_CONFIRM_MAX_SECONDS,
  UI_CONFIRM_MIN_SECONDS,
  VOICE_CONFIRM_AVAILABLE,
  approveConfirm,
  clampTaskApprovalSeconds,
  clampUiConfirmSeconds,
  confirmKeyboardAction,
  countdownSeconds,
  createApiConfirm,
  createUiConfirm,
  denyConfirm,
  setConfirmHover,
  tickConfirm,
  voiceOverAnnouncement,
  withdrawConfirm,
} from "./confirm";

describe("confirm timer constants and clamping", () => {
  it("uses 3s UI default and clamps to 1–10s", () => {
    expect(UI_CONFIRM_DEFAULT_SECONDS).toBe(3);
    expect(UI_CONFIRM_MIN_SECONDS).toBe(1);
    expect(UI_CONFIRM_MAX_SECONDS).toBe(10);
    expect(clampUiConfirmSeconds(3)).toBe(3);
    expect(clampUiConfirmSeconds(0)).toBe(1);
    expect(clampUiConfirmSeconds(-5)).toBe(1);
    expect(clampUiConfirmSeconds(50)).toBe(10);
    expect(clampUiConfirmSeconds(Number.NaN)).toBe(3);
    expect(createUiConfirm().totalMs).toBe(3000);
    expect(createUiConfirm(99).totalMs).toBe(10_000);
    expect(createUiConfirm(0).totalMs).toBe(1000);
  });

  it("keeps API 60s default and task approval 5–900 default 300", () => {
    expect(API_CONFIRM_DEFAULT_SECONDS).toBe(60);
    expect(createApiConfirm().totalMs).toBe(60_000);
    expect(TASK_APPROVAL_DEFAULT_SECONDS).toBe(300);
    expect(TASK_APPROVAL_MIN_SECONDS).toBe(5);
    expect(TASK_APPROVAL_MAX_SECONDS).toBe(900);
    expect(clampTaskApprovalSeconds(1)).toBe(5);
    expect(clampTaskApprovalSeconds(5000)).toBe(900);
    expect(clampTaskApprovalSeconds(Number.NaN)).toBe(300);
  });
});

describe("hover, timeout and terminal outcomes", () => {
  it("pauses hover unless manualOnly and timeout denies + counts rejection", () => {
    let t = createUiConfirm(3);
    t = setConfirmHover(t, true);
    expect(t.hoverPaused).toBe(true);
    t = tickConfirm(t, 5000);
    expect(t.outcome).toBe("pending");
    expect(t.remainingMs).toBe(3000);
    t = setConfirmHover(t, false);
    t = tickConfirm(t, 2000);
    expect(t.remainingMs).toBe(1000);
    t = tickConfirm(t, 1000);
    expect(t.outcome).toBe("timedOut");
    expect(t.rejectionCounted).toBe(true);
    expect(approveConfirm(t, "click", 4000).accepted).toBe(false);

    let manual = createUiConfirm(3, { manualOnly: true });
    manual = setConfirmHover(manual, true);
    expect(manual.hoverPaused).toBe(false);
    manual = tickConfirm(manual, 3000);
    expect(manual.outcome).toBe("timedOut");
  });

  it("does not pause API request-window expiry on hover", () => {
    let api = createApiConfirm(60);
    expect(api.requestWindowLocked).toBe(true);
    api = setConfirmHover(api, true);
    expect(api.hoverPaused).toBe(false);
    api = tickConfirm(api, 60_000);
    expect(api.outcome).toBe("timedOut");
  });

  it("approve/deny/withdraw only apply while pending", () => {
    let t = createUiConfirm(3);
    t = tickConfirm(t, APPROVAL_MIN_ELAPSED_MS);
    const approved = approveConfirm(t, "click");
    expect(approved.accepted).toBe(true);
    expect(approved.state.outcome).toBe("approved");
    expect(approved.state.approvedBy).toBe("click");
    expect(denyConfirm(approved.state).outcome).toBe("approved");

    const denied = denyConfirm(createUiConfirm(3));
    expect(denied.outcome).toBe("denied");
    expect(denied.rejectionCounted).toBe(true);

    const withdrawn = withdrawConfirm(createUiConfirm(3));
    expect(withdrawn.outcome).toBe("withdrawn");
    expect(withdrawn.rejectionCounted).toBe(false);
  });
});

describe("approval source semantics", () => {
  it("accepts click and keyboard only, rejects injected, too-early and voice", () => {
    const fresh = createUiConfirm(3);
    expect(approveConfirm(fresh, "click").accepted).toBe(false);
    expect(approveConfirm(fresh, "click").rejectedReason).toBe("tooEarly");

    const ready = tickConfirm(fresh, APPROVAL_MIN_ELAPSED_MS);
    expect(approveConfirm(ready, "keyboard").accepted).toBe(true);
    expect(approveConfirm(ready, "injected").rejectedReason).toBe("tooEarly");
    expect(approveConfirm(ready, "tooEarly").accepted).toBe(false);
    const voice = approveConfirm(ready, "voice");
    expect(voice.accepted).toBe(false);
    expect(voice.rejectedReason).toBe("voiceUnavailable");
    expect(voice.state.outcome).toBe("pending");
    expect(VOICE_CONFIRM_AVAILABLE).toBe(false);
  });

  it("maps Return and Escape to the default cancel action", () => {
    expect(confirmKeyboardAction("Return")).toBe("cancel");
    expect(confirmKeyboardAction("Enter")).toBe("cancel");
    expect(confirmKeyboardAction("Escape")).toBe("cancel");
    expect(confirmKeyboardAction("a")).toBe("none");
  });

  it("produces countdown and VoiceOver announcements", () => {
    let t = createUiConfirm(3);
    expect(countdownSeconds(t)).toBe(3);
    expect(voiceOverAnnouncement(t)).toContain("3 seconds");
    expect(voiceOverAnnouncement(t)).toContain("Timeout denies");
    t = tickConfirm(t, 2500);
    expect(countdownSeconds(t)).toBe(1);
    expect(voiceOverAnnouncement(t)).toContain("1 second");
    expect(voiceOverAnnouncement({ ...t, outcome: "timedOut" })).toContain("denied");
  });
});
