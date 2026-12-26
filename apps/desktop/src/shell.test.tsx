import { describe, expect, it } from "vitest";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { BackendSnapshot } from "./hooks/useBackend";
import { createMockBackendData, type HelperHealth, type RelayState } from "./lib/bridge";
import { defaultSettings, type DesktopSettings } from "./lib/settings";
import {
  acknowledgeConsent,
  defaultOnboarding,
  goToStep,
  setPermissionsReviewed,
  type OnboardingState,
} from "./lib/onboarding";
import { createPanelSnapshot } from "./lib/panelWindows";
import { App } from "./App";
import { HomeScreen } from "./screens/HomeScreen";
import { TaskBoardScreen } from "./screens/TaskBoardScreen";
import { HistoryScreen } from "./screens/HistoryScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { OnboardingScreen } from "./screens/OnboardingScreen";
import { PointOverlayScreen } from "./screens/PointOverlayScreen";
import { AboutScreen } from "./screens/AboutScreen";
import { SharingPanel } from "./components/home/SharingPanel";
import { PermissionsPanel } from "./components/permissions/PermissionsPanel";
import { NativePanelsPanel } from "./components/panels/NativePanelsPanel";
import { PanelWindowScreen } from "./screens/PanelWindowScreen";
import { PANEL_IDS } from "./lib/panelWindows";

function mockSnapshot(): BackendSnapshot {
  const mock = createMockBackendData();
  return {
    loading: false,
    source: "mock",
    error: null,
    status: mock.status,
    version: mock.version,
    helper: mock.helper,
    relay: mock.relay,
    permissions: mock.permissions,
    specs: mock.specs,
    panels: mock.panels,
    panelError: null,
    refreshingPermissions: false,
    refreshPermissions: async () => {},
    refreshAll: async () => {},
    openPanel: async () => {},
    closePanel: async () => {},
    hidePanels: async () => {},
    setPanelClickThrough: async () => {},
  };
}

function probeSnapshot(helper: HelperHealth, relay: RelayState): BackendSnapshot {
  const base = mockSnapshot();
  return {
    ...base,
    source: "tauri",
    status: {
      ...base.status,
      simulated: false,
      liveProbe: true,
      backendWiring:
        "Real helper/relay Unix-socket probes plus an in-process session service (gd-mcp ControlPlane /agent/task; dry-run default).",
      session: {
        state: helper.available ? "ready" : "blocked",
        simulated: false,
        detail: helper.available
          ? "Session service ready: helper socket available; submit_task uses dry-run by default."
          : "Session service wired but the helper socket is unavailable; submit_task returns a structured 503.",
      },
      helper,
      relay,
    },
    helper,
    relay,
  };
}

const liveHelper: HelperHealth = {
  state: "ok",
  available: true,
  code: "ok",
  simulated: false,
  liveProbe: true,
  detail: "helper health ok at /tmp/native.sock (pid=4242, version=0.1.0, session=active)",
  socketPath: "/tmp/native.sock",
  pid: 4242,
  helperVersion: "0.1.0",
  authRequired: false,
  session: "active",
  accessibility: true,
  screenRecording: true,
};

const liveRelay: RelayState = {
  state: "running",
  available: true,
  code: "ok",
  simulated: false,
  liveProbe: true,
  detail:
    "relay worker run at /tmp/relay.sock · safety(enabled=true, failClosed=true, requireConfirmation=true, highRisk=false, confirmationPending=false, last=allow) · bridge(kind=vhid, ready=true, connected=true, detail=ok) · taps(complete=true, prereqsReady=true, rebuilds=0, disabled=0)",
  socketPath: "/tmp/relay.sock",
  mode: "run",
  schemaVersion: "goldendive.input-relay.status.v1",
  safety: {
    enabled: true,
    failClosed: true,
    requireConfirmation: true,
    highRisk: false,
    confirmationPending: false,
    confirmationRemainingMs: 0,
    last: "allow",
  },
  bridge: {
    kind: "vhid",
    ready: true,
    connected: true,
    kbdReady: true,
    pointingReady: false,
    driverActivated: true,
    driverConnected: true,
    versionMismatch: false,
    bridgePid: 99,
    reportsSent: 12,
    reportsFailed: 1,
    detail: "ok",
  },
  taps: { createdMask: 31, complete: true, prereqsReady: true, rebuilds: 0, disabledCount: 0 },
  forceLock: { state: "unlocked", reason: "none" },
};

function render(node: ReactNode): string {
  return renderToStaticMarkup(node);
}

const noopNavigate = () => {};

describe("shell screens render meaningful content (server-rendered smoke)", () => {
  it("renders the App shell with navigation and blocked consent state", () => {
    const html = render(<App />);
    expect(html).toContain("goldendive");
    expect(html).toContain("Home / HUD");
    expect(html).toContain("Task board");
    expect(html).toContain("Permissions &amp; onboarding");
    expect(html).toContain("Web preview · mock");
    expect(html).toContain("sessions &amp; frames blocked");
    expect(html).toContain("Onboarding incomplete");
  });

  it("renders Home with status, HUD, confirmation, Esc matrix and sharing invariants", () => {
    const html = render(
      <HomeScreen
        backend={mockSnapshot()}
        onboarding={defaultOnboarding()}
        settings={defaultSettings()}
        onUpdateSettings={() => {}}
        onNavigate={noopNavigate}
        resumeNotice={false}
      />,
    );
    expect(html).toContain("Session readiness");
    expect(html).toContain("HUD command bar");
    expect(html).toContain("70–160%");
    expect(html).toContain("Fresh");
    expect(html).toContain("Continue last");
    expect(html).toContain("Allow once (no Return)");
    expect(html).toContain("Cancel (default)");
    expect(html).toContain("voice");
    expect(html).toContain("Esc matrix");
    expect(html).toContain("killAll");
    expect(html).toContain("Overlay, sharingType &amp; model visibility");
    expect(html).toContain("modelCanSeeDraw");
    expect(html).toContain("zero frames");
  });

  it("renders Task board with 4-row cap, six clocks, split act columns and output card", () => {
    const html = render(<TaskBoardScreen settings={defaultSettings()} onUpdateSettings={() => {}} />);
    expect(html).toContain("Task board");
    expect(html).toContain("+1 more (4-row cap)");
    expect(html).toContain("Summarize invoice in Safari");
    expect(html).toContain('data-clock="see"');
    expect(html).toContain('data-clock="act-waiting"');
    expect(html).toContain('data-clock="waiting"');
    expect(html).toContain("totalMs = see + send + think + act + app + check");
    expect(html).toContain("Output card");
    expect(html).toContain("hover pauses");
  });

  it("renders History with groups, approved-only status and copy control", () => {
    const html = render(<HistoryScreen />);
    expect(html).toContain("History");
    expect(html).toContain("Today");
    expect(html).toContain("Yesterday");
    expect(html).toContain("Earlier");
    expect(html).toContain("Summarize invoice in Safari");
    expect(html).toContain("Copy result");
    expect(html).toContain("approved only");
    expect(html).toContain("approved");
  });

  it("renders Settings sections and search field", () => {
    const html = render(
      <SettingsScreen
        settings={defaultSettings()}
        onChange={() => {}}
        onboarding={defaultOnboarding()}
        backend={mockSnapshot()}
        onNavigate={noopNavigate}
      />,
    );
    for (const title of [
      "General",
      "Safety &amp; Privacy",
      "Voice",
      "Shortcuts",
      "Point overlay",
      "Windows &amp; panels",
      "Model &amp; Service",
      "Permissions",
      "About",
    ]) {
      expect(html).toContain(title);
    }
    expect(html).toContain("Search settings");
    expect(html).toContain("UI confirmation countdown");
    expect(html).toContain("manualOnly");
    expect(html).toContain("Voice runtime");
    expect(html).toContain("voice://event");
  });

  it("renders Point overlay with off-by-default, fade and .none invariants", () => {
    const html = render(<PointOverlayScreen settings={defaultSettings()} onUpdateSettings={() => {}} />);
    expect(html).toContain("Point overlay controls");
    expect(html).toContain("off by default");
    expect(html).toContain("screenSaver");
    expect(html).toContain(".none");
    expect(html).toContain("3s");
    expect(html).toContain("10min");
    expect(html).toContain("Place demo mark");
  });

  it("renders About/diagnostics with command boundary and explicit gaps", () => {
    const html = render(<AboutScreen backend={mockSnapshot()} onboarding={defaultOnboarding()} onNavigate={noopNavigate} />);
    expect(html).toContain("About goldendive");
    expect(html).toContain("Tauri command surface");
    expect(html).toContain("permission_status");
    expect(html).toContain("not implemented");
    expect(html).toContain("Remaining gaps");
    expect(html).toContain("glisse");
  });

  it("renders live helper/relay probe results and parsed relay details", () => {
    const snapshot = probeSnapshot(liveHelper, liveRelay);
    const about = render(<AboutScreen backend={snapshot} onboarding={defaultOnboarding()} onNavigate={noopNavigate} />);
    expect(about).toContain("Tauri backend · live helper/relay probes");
    expect(about).toContain("live probe");
    expect(about).toContain("helper health ok at /tmp/native.sock");
    expect(about).toContain("relay worker run at /tmp/relay.sock");
    expect(about).toContain("Relay safety / bridge / taps");
    expect(about).toContain("highRisk=false");
    expect(about).toContain("failClosed=true");
    expect(about).toContain("bridge vhid ready=true");
    expect(about).toContain("taps complete=true");
    // Session/helper/relay are all real probes here; no stub/mock pill remains.
    expect(about.match(/stub \/ mock/g)?.length ?? 0).toBe(0);
    expect(about).toContain("session_status");
    expect(about).toContain("submit_task");
    expect(about).toContain("ready");

    const home = render(
      <HomeScreen
        backend={snapshot}
        onboarding={defaultOnboarding()}
        settings={defaultSettings()}
        onUpdateSettings={() => {}}
        onNavigate={noopNavigate}
        resumeNotice={false}
      />,
    );
    expect(home).toContain("Tauri backend · live helper/relay probes");
    expect(home).toContain("relay highRisk=false");
    expect(home).toContain("bridge vhid ready=true");
    expect(home).toContain("taps complete=true");
  });

  it("renders unavailable/timeout/malformed probe states without fake success", () => {
    const helper: HelperHealth = {
      state: "unavailable",
      available: false,
      code: "timeout",
      simulated: false,
      liveProbe: true,
      detail: "helper probe timed out waiting for a reply from /tmp/native.sock",
      socketPath: "/tmp/native.sock",
    };
    const relay: RelayState = {
      state: "unavailable",
      available: false,
      code: "malformed_reply",
      simulated: false,
      liveProbe: true,
      detail: "malformed relay status reply from /tmp/relay.sock: expected value",
      socketPath: "/tmp/relay.sock",
    };
    const snapshot = probeSnapshot(helper, relay);
    const about = render(<AboutScreen backend={snapshot} onboarding={defaultOnboarding()} onNavigate={noopNavigate} />);
    expect(about).toContain("unavailable");
    expect(about).toContain("timeout");
    expect(about).toContain("malformed_reply");
    expect(about).toContain("helper probe timed out");
    expect(about).toContain("malformed relay status reply");
    expect(about).toContain("live probe");
    expect(about).not.toContain("helper health ok");
    expect(about).not.toContain("Relay safety / bridge / taps");
    expect(about.match(/stub \/ mock/g)?.length ?? 0).toBe(0);
    expect(about).toContain("blocked");
    expect(about).toContain("503");

    const home = render(
      <HomeScreen
        backend={snapshot}
        onboarding={defaultOnboarding()}
        settings={defaultSettings()}
        onUpdateSettings={() => {}}
        onNavigate={noopNavigate}
        resumeNotice={false}
      />,
    );
    expect(home).toContain("timeout");
    expect(home).toContain("malformed_reply");
    expect(home).not.toContain("relay highRisk");
  });
});

describe("onboarding and permissions UI", () => {
  it("renders 7-step onboarding with locked gates and consent step", () => {
    let state: OnboardingState = defaultOnboarding();
    const welcomeHtml = render(
      <OnboardingScreen onboarding={state} onOnboardingChange={() => {}} backend={mockSnapshot()} resumeNotice={false} />,
    );
    expect(welcomeHtml).toContain("Step 1 of 7");
    expect(welcomeHtml).toContain("First disclosure &amp; recipient consent");
    expect(welcomeHtml).toContain("required gate");
    expect(welcomeHtml).toContain("sessions &amp; frames blocked");
    expect(welcomeHtml).toContain("Complete the required gate first");

    state = goToStep(state, 1);
    const consentHtml = render(
      <OnboardingScreen onboarding={state} onOnboardingChange={() => {}} backend={mockSnapshot()} resumeNotice={false} />,
    );
    expect(consentHtml).toContain("Record consent for these recipients");
    expect(consentHtml).toContain("dashscope.aliyuncs.com");
    expect(consentHtml).toContain("ark.cn-beijing.volces.com");
    expect(consentHtml).toContain("consent required to continue");
    expect(consentHtml).toContain("disabled");
  });

  it("shows recorded consent and completion state", () => {
    let state = defaultOnboarding();
    state = goToStep(state, 1);
    state = acknowledgeConsent(state, "2026-12-25T10:00:00.000Z");
    const recordedHtml = render(
      <OnboardingScreen onboarding={state} onOnboardingChange={() => {}} backend={mockSnapshot()} resumeNotice={false} />,
    );
    expect(recordedHtml).toContain("Consent recorded at 2026-12-25T10:00:00.000Z");
    expect(recordedHtml).toContain("Revoke consent");

    state = setPermissionsReviewed(state, true);
    state = goToStep(state, 6);
    state = { ...state, completedAt: "2026-12-25T10:10:00.000Z" };
    const doneHtml = render(
      <OnboardingScreen onboarding={state} onOnboardingChange={() => {}} backend={mockSnapshot()} resumeNotice={false} />,
    );
    expect(doneHtml).toContain("Onboarding complete at 2026-12-25T10:10:00.000Z");
    expect(doneHtml).toContain("onboarding complete");
  });

  it("renders four TCC items in order and driver extension with mock honesty", () => {
    const html = render(<PermissionsPanel backend={mockSnapshot()} />);
    expect(html).toContain("mock / web preview");
    expect(html).toContain("not probed");
    expect(html).toContain("Accessibility");
    expect(html).toContain("Screen Recording");
    expect(html).toContain("Microphone");
    expect(html).toContain("Input Monitoring");
    expect(html).toContain("Karabiner driver extension");
    expect(html).toContain("Owner step");
    const order = ["permission-accessibility", "permission-screenRecording", "permission-microphone", "permission-inputMonitoring"].map(
      (id) => html.indexOf(id),
    );
    expect(order.every((index) => index >= 0)).toBe(true);
    expect([...order].sort((a, b) => a - b)).toEqual(order);
  });
});

describe("sharing / model-visible UI state", () => {
  function sharingHtml(settings: DesktopSettings): string {
    const snapshot = mockSnapshot();
    return render(
      <SharingPanel
        settings={settings}
        onChange={() => {}}
        backendSpecs={snapshot.specs}
        specsSource="mock test"
      />,
    );
  }

  it("keeps draw hidden and .none by default", () => {
    const html = sharingHtml(defaultSettings());
    expect(html).toContain("draw hidden");
    expect(html).toContain(".none");
    expect(html).not.toContain("draw visible to model");
  });

  it("shows .readOnly only for screen capture + non-private + opt-in toggle", () => {
    const visible = sharingHtml({
      ...defaultSettings(),
      captureMode: "screen",
      modelVisibleToggle: true,
      privateWindow: false,
    });
    expect(visible).toContain("draw visible to model");
    expect(visible).toContain(".readOnly");
    expect(visible).toContain("model-visible opt-in");

    const privateHtml = sharingHtml({
      ...defaultSettings(),
      captureMode: "screen",
      modelVisibleToggle: true,
      privateWindow: true,
    });
    expect(privateHtml).toContain("draw hidden");
    expect(privateHtml).not.toContain("draw visible to model");

    const windowCapture = sharingHtml({
      ...defaultSettings(),
      captureMode: "window",
      modelVisibleToggle: true,
      privateWindow: false,
    });
    expect(windowCapture).toContain("draw hidden");
  });
});

describe("native panel windows UI", () => {
  type PanelOpenState = NonNullable<NonNullable<Parameters<typeof createPanelSnapshot>[0]>["open"]>;

  function tauriPanelsSnapshot(open: PanelOpenState = {}) {
    const base = mockSnapshot();
    return {
      ...base,
      source: "tauri" as const,
      status: { ...base.status, simulated: false, liveProbe: true },
      panels: createPanelSnapshot({ supported: true, platform: "macos", open }),
    };
  }

  it("disables panel controls in web preview and never claims an OS window", () => {
    const html = render(
      <NativePanelsPanel backend={mockSnapshot()} settings={defaultSettings()} />,
    );
    expect(html).toContain("Native panel windows");
    expect(html).toContain("Tauri runtime required");
    expect(html).toContain("no OS window is created");
    expect(html).toContain("mock snapshot");
    expect(html).toContain("Point is off by default");
    expect(html).toContain("disabled");
    expect(html).toContain("closed");
  });

  it("renders implemented vs limited status for real Tauri panel state", () => {
    const backend = tauriPanelsSnapshot({
      hud: { visible: true, clickThrough: true },
      point: { visible: true },
    });
    const html = render(<NativePanelsPanel backend={backend} settings={defaultSettings()} />);
    expect(html).toContain("2 visible · 2 open");
    expect(html).toContain("visible");
    expect(html).toContain("Click-through: on");
    expect(html).toContain("Implemented:");
    expect(html).toContain("Limited / unsupported:");
    expect(html).toContain("NSPanel nonactivating");
    expect(html).toContain("screenSaver");
    expect(html).toContain("NSVisualEffectView");
    expect(html).toContain("CGEventTap");
    expect(html).toContain("content_protected");
    expect(html).toContain("private (.none)");
    expect(html).toContain("readOnly");
    expect(html).toContain("level approximated");
    expect(html).toContain("Point is off by default. Enable it in Settings");
  });

  it("allows opening the Point panel only when the off-by-default setting is enabled", () => {
    const backend = tauriPanelsSnapshot();
    const disabled = render(<NativePanelsPanel backend={backend} settings={defaultSettings()} />);
    const enabled = render(
      <NativePanelsPanel
        backend={backend}
        settings={{ ...defaultSettings(), point: { ...defaultSettings().point, enabled: true } }}
      />,
    );
    expect(disabled).toContain("Point is off by default. Enable it in Settings");
    expect(enabled).not.toContain("Point is off by default. Enable it in Settings");
  });

  it("renders dedicated minimal routes for every panel id", () => {
    const expected: Record<(typeof PANEL_IDS)[number], string[]> = {
      hud: ["HUD command bar", "panel-hud", "?panel=hud", "HUD command bar window", "NSPanel"],
      draw: ["Draw / overlay", "panel-draw", "?panel=draw", "click-through on", "sharing none"],
      point: ["Point overlay", "panel-point", "?panel=point", "Point is off by default", "screenSaver"],
      taskboard: ["Task board", "panel-taskboard", "?panel=taskboard", "Task board window", "WindowKind::Dashboard"],
      output: ["Output card", "panel-output", "?panel=output", "Output card window", "readOnly"],
    };
    for (const panel of PANEL_IDS) {
      const html = render(<PanelWindowScreen panel={panel} />);
      expect(html).toContain(`data-testid="panel-window-${panel}"`);
      for (const needle of expected[panel]) {
        expect(html, `${panel} should contain ${needle}`).toContain(needle);
      }
    }
  });

  it("renders live session bodies in HUD/TaskBoard/Output panels and keeps Draw/Point placeholders", () => {
    const hud = render(<PanelWindowScreen panel="hud" />);
    expect(hud).toContain('data-testid="panel-live-hud"');
    const taskboard = render(<PanelWindowScreen panel="taskboard" />);
    expect(taskboard).toContain('data-testid="task-board"');
    const output = render(<PanelWindowScreen panel="output" />);
    expect(output).toContain('data-testid="output-card"');
    const draw = render(<PanelWindowScreen panel="draw" />);
    expect(draw).toContain("Draw / overlay surface");
    expect(draw).not.toContain("panel-live-hud");
    const point = render(<PanelWindowScreen panel="point" />);
    expect(point).toContain("Point overlay surface");
    expect(point).not.toContain("panel-live-hud");
  });

  it("renders the panel section on Home and Settings", () => {
    const home = render(
      <HomeScreen
        backend={mockSnapshot()}
        onboarding={defaultOnboarding()}
        settings={defaultSettings()}
        onUpdateSettings={() => {}}
        onNavigate={noopNavigate}
        resumeNotice={false}
      />,
    );
    expect(home).toContain("Native panel windows");
    const settings = render(
      <SettingsScreen
        settings={defaultSettings()}
        onChange={() => {}}
        onboarding={defaultOnboarding()}
        backend={tauriPanelsSnapshot({ hud: { visible: true } })}
        onNavigate={noopNavigate}
      />,
    );
    expect(settings).toContain("Windows &amp; panels");
    expect(settings).toContain("Hide all panels");
  });
});
