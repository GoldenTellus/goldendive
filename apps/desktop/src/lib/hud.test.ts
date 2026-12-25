import { describe, expect, it } from "vitest";
import {
  HUD_DRAG_THRESHOLD_PT,
  HUD_SCALE_DEFAULT,
  HUD_SCALE_MAX,
  HUD_SCALE_MIN,
  HUD_SCALE_STEP,
  HUD_SHORTCUTS,
  applyHudShortcut,
  blurHud,
  canCloseOnOutsideClick,
  clampHudScale,
  createHudState,
  focusHudOnClick,
  isDragBeyondThreshold,
  isHudPhaseActive,
  outsideClickHud,
  reopenHud,
  setHudInputMode,
  setHudListening,
  setHudPhase,
  setHudScale,
} from "./hud";

describe("HUD phase and listening independence", () => {
  it("matches gd-desktop active/close helpers", () => {
    expect(canCloseOnOutsideClick("idle")).toBe(true);
    expect(canCloseOnOutsideClick("running")).toBe(false);
    expect(canCloseOnOutsideClick("queued")).toBe(false);
    expect(canCloseOnOutsideClick("finished")).toBe(false);
    expect(canCloseOnOutsideClick("failed")).toBe(false);
    expect(isHudPhaseActive("running")).toBe(true);
    expect(isHudPhaseActive("queued")).toBe(true);
    expect(isHudPhaseActive("idle")).toBe(false);
    expect(isHudPhaseActive("finished")).toBe(false);
    expect(isHudPhaseActive("failed")).toBe(false);
  });

  it("keeps listening independent from run phase and supports pause state", () => {
    let hud = createHudState({ phase: "running", listening: true });
    hud = setHudPhase(hud, "finished");
    expect(hud.listening).toBe(true);
    hud = setHudListening(hud, false);
    expect(hud.listening).toBe(false);
    expect(hud.listeningPaused).toBe(false);
  });

  it("supports fresh, steer and continueLast input modes", () => {
    const hud = createHudState();
    expect(hud.inputMode).toBe("fresh");
    expect(setHudInputMode(hud, "steer").inputMode).toBe("steer");
    expect(setHudInputMode(hud, "continueLast").inputMode).toBe("continueLast");
  });
});

describe("HUD scale 70–160% in 10% steps and shortcuts", () => {
  it("clamps and snaps scale", () => {
    expect([HUD_SCALE_MIN, HUD_SCALE_MAX, HUD_SCALE_STEP, HUD_SCALE_DEFAULT]).toEqual([70, 160, 10, 100]);
    expect(clampHudScale(50)).toBe(70);
    expect(clampHudScale(200)).toBe(160);
    expect(clampHudScale(74)).toBe(70);
    expect(clampHudScale(75)).toBe(80);
    expect(clampHudScale(76)).toBe(80);
    expect(clampHudScale(154)).toBe(150);
    expect(clampHudScale(156)).toBe(160);
    expect(clampHudScale(Number.NaN)).toBe(100);
    expect(setHudScale(createHudState(), 130).scalePercent).toBe(130);
  });

  it("handles ⌘N, ⌘=, ⌘+, ⌘−, ⌘0 shortcuts only with meta", () => {
    let hud = createHudState();
    expect(applyHudShortcut(hud, "=", false).action).toBe("none");
    expect(applyHudShortcut(hud, "=", true).state.scalePercent).toBe(110);
    expect(applyHudShortcut(createHudState({ scalePercent: 160 }), "+", true).state.scalePercent).toBe(160);
    expect(applyHudShortcut(createHudState({ scalePercent: 70 }), "-", true).state.scalePercent).toBe(70);
    expect(applyHudShortcut(createHudState({ scalePercent: 140 }), "-", true).state.scalePercent).toBe(130);
    expect(applyHudShortcut(createHudState({ scalePercent: 140 }), "0", true).state.scalePercent).toBe(100);
    expect(applyHudShortcut(hud, "n", true).action).toBe("newTask");
    expect(applyHudShortcut(hud, "x", true).action).toBe("none");
    const shortcutKeys = HUD_SHORTCUTS.map((shortcut) => shortcut.keys);
    for (const key of ["⌘N", "⌘=", "⌘+", "⌘−", "⌘0"]) expect(shortcutKeys).toContain(key);
  });
});

describe("drag, key focus and outside click", () => {
  it("treats drags >=3pt as drags and shorter as clicks", () => {
    expect(HUD_DRAG_THRESHOLD_PT).toBe(3);
    expect(isDragBeyondThreshold(2.9, 0)).toBe(false);
    expect(isDragBeyondThreshold(3, 0)).toBe(true);
    expect(isDragBeyondThreshold(3, 4)).toBe(true);
    expect(isDragBeyondThreshold(2, 2)).toBe(false);
  });

  it("takes key only on click, not hover", () => {
    let hud = createHudState();
    expect(hud.focusedKey).toBe(false);
    hud = focusHudOnClick(hud);
    expect(hud.focusedKey).toBe(true);
    hud = blurHud(hud);
    expect(hud.focusedKey).toBe(false);
  });

  it("outside click closes only an idle HUD", () => {
    const idle = createHudState({ phase: "idle" });
    const closed = outsideClickHud(idle);
    expect(closed.visible).toBe(false);
    expect(closed.focusedKey).toBe(false);
    expect(reopenHud(closed).visible).toBe(true);

    for (const phase of ["running", "queued", "finished", "failed"] as const) {
      const hud = createHudState({ phase, visible: true });
      expect(outsideClickHud(hud).visible).toBe(true);
    }
  });
});
