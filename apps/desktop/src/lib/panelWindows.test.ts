import { describe, expect, it } from "vitest";
import {
  MOCK_PANEL_DETAIL,
  PANEL_IDS,
  PANEL_STATE_EVENT,
  PANEL_TITLES,
  PANEL_WINDOW_LABELS,
  createMockPanelSnapshot,
  createPanelSnapshot,
  createUnavailablePanelSnapshot,
  isPanelId,
  panelCapabilitiesFor,
  panelEntryFor,
  panelLimitationsFor,
  panelMonitorLabel,
  panelRouteFor,
  panelSpecFor,
  parsePanelRoute,
} from "./panelWindows";
import { specFor } from "./panels";

describe("panel route parsing and allowlist", () => {
  it("accepts only the five allowlisted panel ids", () => {
    expect(PANEL_IDS).toEqual(["hud", "draw", "point", "taskboard", "output"]);
    for (const id of PANEL_IDS) {
      expect(isPanelId(id)).toBe(true);
      expect(panelRouteFor(id)).toBe(`?panel=${id}`);
    }
    for (const bad of ["", "overlay", "dashboard", "settings", "../hud", "HUD", "hud,draw"]) {
      expect(isPanelId(bad)).toBe(false);
    }
  });

  it("parses query and hash routes without accepting arbitrary panel names", () => {
    expect(parsePanelRoute("?panel=hud", "")).toBe("hud");
    expect(parsePanelRoute("?foo=1&panel=draw", "")).toBe("draw");
    expect(parsePanelRoute("", "#panel=point")).toBe("point");
    expect(parsePanelRoute("", "#/?panel=taskboard")).toBe("taskboard");
    expect(parsePanelRoute("", "#/panel?panel=output")).toBe("output");
    expect(parsePanelRoute("?panel=overlay", "")).toBeNull();
    expect(parsePanelRoute("?panel=../hud", "")).toBeNull();
    expect(parsePanelRoute("", "")).toBeNull();
    expect(parsePanelRoute("?panel=", "")).toBeNull();
  });
});

describe("panel spec mapping mirrors the Rust backend", () => {
  it("maps taskboard to Dashboard and every other panel to its own WindowKind", () => {
    expect(panelSpecFor("hud")).toEqual(specFor("hud"));
    expect(panelSpecFor("draw")).toEqual(specFor("draw"));
    expect(panelSpecFor("point")).toEqual(specFor("point"));
    expect(panelSpecFor("taskboard")).toEqual(specFor("dashboard"));
    expect(panelSpecFor("output")).toEqual(specFor("output"));
    expect(PANEL_TITLES.taskboard).toBe("Task board");
    expect(PANEL_WINDOW_LABELS.point).toBe("panel-point");
  });

  it("formats monitor labels for the selector with primary and geometry details", () => {
    expect(
      panelMonitorLabel({
        index: 0,
        name: "Built-in Display",
        width: 3024,
        height: 1964,
        scaleFactor: 2,
        position: { x: 0, y: 0 },
        primary: true,
      }),
    ).toBe("Built-in Display (primary) · 3024×1964 @2.00x");
    expect(
      panelMonitorLabel({
        index: 2,
        name: null,
        width: 1920,
        height: 1080,
        scaleFactor: 1,
        position: { x: 0, y: 0 },
        primary: false,
      }),
    ).toBe("Display 3 · 1920×1080 @1.00x");
  });

  it("derives safe defaults: overlay click-through/private, HUD/output readOnly, point off", () => {
    const snapshot = createMockPanelSnapshot();
    expect(snapshot.simulated).toBe(true);
    expect(snapshot.supported).toBe(false);
    expect(snapshot.liveProbe).toBe(false);
    expect(snapshot.detail).toBe(MOCK_PANEL_DETAIL);
    expect(snapshot.event).toBe(PANEL_STATE_EVENT);
    expect(snapshot.panels.map((panel) => panel.kind)).toEqual([...PANEL_IDS]);
    expect(snapshot.panels.every((panel) => !panel.open && !panel.visible)).toBe(true);
    expect(snapshot.openCount).toBe(0);
    expect(snapshot.visibleCount).toBe(0);

    const byKind = (kind: (typeof PANEL_IDS)[number]) =>
      snapshot.panels.find((panel) => panel.kind === kind)!;
    expect(byKind("draw").defaultClickThrough).toBe(true);
    expect(byKind("draw").contentProtected).toBe(true);
    expect(byKind("draw").sharing).toBe("none");
    expect(byKind("point").defaultClickThrough).toBe(true);
    expect(byKind("point").contentProtected).toBe(true);
    expect(byKind("point").open).toBe(false);
    expect(byKind("hud").defaultClickThrough).toBe(false);
    expect(byKind("hud").contentProtected).toBe(false);
    expect(byKind("output").defaultClickThrough).toBe(true);
    expect(byKind("output").contentProtected).toBe(false);
    expect(byKind("taskboard").defaultClickThrough).toBe(false);
    expect(byKind("taskboard").contentProtected).toBe(false);
  });

  it("reports implemented vs limited capabilities honestly", () => {
    const hud = panelCapabilitiesFor("hud");
    expect(hud).toMatchObject({
      alwaysOnTop: true,
      transparent: true,
      decorationsOff: true,
      skipTaskbar: true,
      visibleOnAllWorkspaces: true,
      focusable: true,
      clickThrough: true,
      sharingTypeViaContentProtected: true,
      levelExact: true,
      nonactivatingPanel: false,
      screenSaverLevel: false,
      visualEffectView: false,
      eventTap: false,
    });
    const draw = panelCapabilitiesFor("draw");
    expect(draw).toMatchObject({ alwaysOnTop: true, focusable: false, levelExact: false });
    const point = panelCapabilitiesFor("point");
    expect(point).toMatchObject({ alwaysOnTop: true, focusable: false, levelExact: false });
    const board = panelCapabilitiesFor("taskboard");
    expect(board).toMatchObject({ alwaysOnTop: false, focusable: true, levelExact: true });

    for (const kind of PANEL_IDS) {
      const limitations = panelLimitationsFor(kind).join(" ");
      expect(limitations).toContain("NSPanel nonactivating");
      expect(limitations).toContain("content_protected");
      expect(limitations).toContain("NSVisualEffectView");
      expect(limitations).toContain("CGEventTap");
      expect(limitations).toContain("CanJoinAllSpaces");
    }
    expect(panelLimitationsFor("draw").join(" ")).toContain("screenSaverMinusOne");
    expect(panelLimitationsFor("point").join(" ")).toContain("off by default");
    expect(panelLimitationsFor("taskboard").join(" ")).toContain("WindowKind::Dashboard");
  });

  it("tracks open, visible and click-through override in snapshots", () => {
    const snapshot = createPanelSnapshot({
      supported: true,
      platform: "macos",
      open: {
        hud: { visible: true, clickThrough: true },
        draw: { visible: true },
        point: { visible: false },
      },
    });
    expect(snapshot.simulated).toBe(false);
    expect(snapshot.supported).toBe(true);
    expect(snapshot.liveProbe).toBe(false);
    expect(snapshot.openCount).toBe(3);
    expect(snapshot.visibleCount).toBe(2);
    const byKind = (kind: (typeof PANEL_IDS)[number]) =>
      snapshot.panels.find((panel) => panel.kind === kind)!;
    expect(byKind("hud")).toMatchObject({ open: true, visible: true, clickThrough: true, defaultClickThrough: false });
    expect(byKind("draw")).toMatchObject({ open: true, visible: true, clickThrough: true, defaultClickThrough: true });
    expect(byKind("point")).toMatchObject({ open: true, visible: false, clickThrough: true });
    expect(byKind("output")).toMatchObject({ open: false, visible: false });
  });

  it("defaults closed entries and unavailable snapshots without claiming windows", () => {
    const closed = panelEntryFor("hud");
    expect(closed.open).toBe(false);
    expect(closed.visible).toBe(false);
    expect(closed.clickThrough).toBe(closed.defaultClickThrough);
    const openWindow = panelEntryFor("draw", { open: true, visible: true });
    expect(openWindow.open).toBe(true);
    expect(openWindow.visible).toBe(true);

    const unavailable = createUnavailablePanelSnapshot("ipc unavailable");
    expect(unavailable.supported).toBe(false);
    expect(unavailable.simulated).toBe(false);
    expect(unavailable.liveProbe).toBe(false);
    expect(unavailable.platform).toBe("unavailable");
    expect(unavailable.detail).toContain("ipc unavailable");
    expect(unavailable.panels.every((panel) => !panel.open)).toBe(true);
  });
});
