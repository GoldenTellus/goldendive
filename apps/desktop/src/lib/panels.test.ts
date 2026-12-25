import { describe, expect, it } from "vitest";
import {
  PANEL_SPECS,
  WINDOW_KINDS,
  createOverlayState,
  effectiveSharing,
  modelCanSeeDraw,
  overlayFlags,
  selectCaptureMode,
  setModelVisibleToggle,
  setOverlayPhase,
  setPrivateWindow,
  sharingProbeInfo,
  specFor,
} from "./panels";

describe("panel specs mirror gd-desktop/ADR-0001", () => {
  it("covers all ten window kinds", () => {
    expect(WINDOW_KINDS).toHaveLength(10);
    expect(Object.keys(PANEL_SPECS)).toHaveLength(10);
  });

  it("hides floating overlays with explicit none sharing", () => {
    for (const kind of ["overlay", "draw", "confirm", "island", "point", "permissionHelper"] as const) {
      expect(specFor(kind).sharing).toBe("none");
      expect(specFor(kind).nonactivating).toBe(true);
    }
    expect(specFor("overlay").level).toBe("screenSaver");
    expect(specFor("draw").level).toBe("screenSaverMinusOne");
    expect(specFor("draw").keyPolicy).toBe("never");
    expect(specFor("draw").clickThrough).toBe(true);
    expect(specFor("point").keyPolicy).toBe("never");
    expect(specFor("island").keyPolicy).toBe("typingOrApproval");
  });

  it("keeps HUD/output conservative readOnly pending probe and normal windows key", () => {
    expect(specFor("hud").level).toBe("floating");
    expect(specFor("hud").keyPolicy).toBe("whenClicked");
    expect(specFor("hud").sharing).toBe("readOnly");
    expect(specFor("output").sharing).toBe("readOnly");
    const settings = specFor("settings");
    expect(settings).toMatchObject({ level: "normal", nonactivating: false, keyPolicy: "always", sharing: "readOnly" });
    expect(specFor("dashboard").keyPolicy).toBe("always");
  });

  it("labels sharing probe status without claiming a live probe", () => {
    expect(sharingProbeInfo("overlay").label).toBe("explicit-none");
    expect(sharingProbeInfo("hud").label).toBe("poc-pending-conservative-readOnly");
    expect(sharingProbeInfo("output").label).toBe("poc-pending-conservative-readOnly");
    expect(sharingProbeInfo("settings").label).toBe("normal-window-readOnly");
    for (const kind of WINDOW_KINDS) expect(sharingProbeInfo(kind).liveProbe).toBe(false);
  });
});

describe("model-visible draw layer rule: screen capture && !private", () => {
  it("evaluates the truth table", () => {
    expect(modelCanSeeDraw("none", false, true)).toBe(false);
    expect(modelCanSeeDraw("window", false, true)).toBe(false);
    expect(modelCanSeeDraw("screen", true, true)).toBe(false);
    expect(modelCanSeeDraw("screen", false, false)).toBe(false);
    expect(modelCanSeeDraw("screen", false, true)).toBe(true);
  });

  it("requires opt-in toggle and switches draw sharing to readOnly only when visible", () => {
    let state = createOverlayState();
    expect(state.drawSharing).toBe("none");
    expect(state.modelCanSeeDraw).toBe(false);

    state = selectCaptureMode(state, "screen");
    expect(state.drawSharing).toBe("none");

    state = setModelVisibleToggle(state, true);
    expect(state.modelCanSeeDraw).toBe(true);
    expect(state.drawSharing).toBe("readOnly");
    expect(state.resendWindowList).toBe(true);

    const same = setModelVisibleToggle(state, true);
    expect(same.resendWindowList).toBe(false);
  });

  it("forces draw sharing to none for private windows and requests window-list resend", () => {
    let state = createOverlayState({ captureMode: "screen", modelVisibleToggle: true });
    expect(state.drawSharing).toBe("readOnly");
    state = setPrivateWindow(state, true);
    expect(state.modelCanSeeDraw).toBe(false);
    expect(state.drawSharing).toBe("none");
    expect(state.resendWindowList).toBe(true);
    expect(effectiveSharing("draw", state)).toBe("none");

    state = setPrivateWindow(state, false);
    expect(state.drawSharing).toBe("readOnly");
    expect(state.resendWindowList).toBe(true);
  });

  it("private windows never include the draw layer regardless of toggle/capture", () => {
    for (const capture of ["none", "window", "screen"] as const) {
      for (const toggle of [false, true]) {
        expect(modelCanSeeDraw(capture, true, toggle)).toBe(false);
      }
    }
  });

  it("uses overlay state for draw and spec for other kinds", () => {
    const state = createOverlayState({ captureMode: "screen", modelVisibleToggle: true });
    expect(effectiveSharing("draw", state)).toBe("readOnly");
    expect(effectiveSharing("overlay", state)).toBe("none");
    expect(effectiveSharing("hud", state)).toBe("readOnly");
  });
});

describe("explicit overlay state machine", () => {
  it("only the confirm pill takes the key and clicks", () => {
    let state = createOverlayState({ phase: "passive" });
    expect(overlayFlags(state)).toMatchObject({
      level: "screenSaver",
      nonactivating: true,
      clickThrough: true,
      canBecomeKey: false,
      swallowMouse: false,
      hitTest: "none",
      sharing: "none",
    });
    state = setOverlayPhase(state, "confirmPill");
    expect(overlayFlags(state)).toMatchObject({
      clickThrough: false,
      canBecomeKey: true,
      swallowMouse: true,
      hitTest: "pillOnly",
    });
    state = setOverlayPhase(state, "drawing");
    expect(overlayFlags(state)).toMatchObject({ clickThrough: true, canBecomeKey: false, hitTest: "cardOnly" });
  });
});
