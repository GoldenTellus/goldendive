import { useState } from "react";
import { Button, SegmentedControl, Slider, Switch } from "glisse";
import { Card, DemoBanner, Notice, Row, StatusPill } from "../ui";
import {
  HUD_INPUT_MODES,
  HUD_PHASES,
  HUD_SCALE_MAX,
  HUD_SCALE_MIN,
  HUD_SCALE_STEP,
  applyHudShortcut,
  blurHud,
  canCloseOnOutsideClick,
  createHudState,
  focusHudOnClick,
  isHudPhaseActive,
  outsideClickHud,
  reopenHud,
  setHudInputMode,
  setHudListening,
  setHudPhase,
  setHudScale,
  type HudInputMode,
  type HudPhase,
  type HudState,
} from "../../lib/hud";
import { createEscRuntime, createEscState, pressEsc } from "../../lib/esc";
import { specFor, sharingProbeInfo } from "../../lib/panels";

const INPUT_LABELS: Record<HudInputMode, string> = {
  fresh: "Fresh",
  steer: "Steer",
  continueLast: "Continue last",
};

const PHASE_LABELS: Record<HudPhase, string> = {
  idle: "Idle",
  running: "Running",
  queued: "Queued",
  finished: "Finished",
  failed: "Failed",
};

export function HudPanel() {
  const [hud, setHud] = useState<HudState>(() => createHudState());
  const [escState, setEscState] = useState(createEscState);
  const [lastAction, setLastAction] = useState("No HUD shortcut yet.");

  const probe = sharingProbeInfo("hud");
  const spec = specFor("hud");

  function simulateShortcut(key: string) {
    const result = applyHudShortcut(hud, key, true);
    setHud(result.state);
    setLastAction(`⌘${key.toUpperCase()} → ${result.action} (scale ${result.state.scalePercent}%)`);
  }

  function handleHudEsc() {
    const runtime = createEscRuntime({
      listening: hud.listening,
      listeningPaused: hud.listeningPaused,
      speechActive: hud.listening,
      inkCount: 0,
      runActive: isHudPhaseActive(hud.phase),
      approvalPending: false,
      captureActive: false,
      hudOpen: hud.visible,
      label: hud.phase,
    });
    const result = pressEsc(escState, "hud", runtime, Date.now());
    let next = hud;
    if (result.killAll) {
      next = { ...hud, listening: false, listeningPaused: true, phase: "idle", focusedKey: false };
      setEscState(createEscState());
    } else {
      setEscState(result.state);
      if (result.action === "hudStopListening") next = { ...hud, listening: false };
      else if (result.action === "hudStopRun") next = { ...hud, phase: "idle" };
      else if (result.action === "hudClose") next = { ...hud, visible: false, focusedKey: false };
    }
    setHud(next);
    setLastAction(result.killAll ? "HUD Esc ×2 → killAll (paused)" : `HUD Esc → ${result.action}`);
  }

  return (
    <Card
      title="HUD command bar"
      subtitle="Nonactivating floating panel state, input modes, scale and Esc order"
      badge={<StatusPill tone="info">floating · {spec.keyPolicy}</StatusPill>}
      testId="hud-panel"
    >
      <DemoBanner>
        Local demo state only — the HUD panel window (opened from Native panel windows) is a transparent Tauri WebView
        window, not an NSPanel. HUD sharingType is {probe.sharing} ({probe.label}) via content_protected; runtime probe
        pending.
      </DemoBanner>
      <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
        <SegmentedControl
          aria-label="HUD run phase"
          value={hud.phase}
          onValueChange={(value) => {
            setHud(setHudPhase(hud, value as HudPhase));
            setLastAction(`Run phase → ${value}`);
          }}
          items={HUD_PHASES.map((phase) => ({ value: phase, label: PHASE_LABELS[phase] }))}
        />
        <StatusPill tone={isHudPhaseActive(hud.phase) ? "info" : "neutral"}>
          {hud.visible ? "visible" : "hidden"}
        </StatusPill>
        {hud.listeningPaused ? <StatusPill tone="warn">listening paused</StatusPill> : null}
      </div>

      <Row label="Listening" hint="Listening is independent from the run phase (running/queued/idle/finished/failed).">
        <Switch
          aria-label="HUD listening"
          checked={hud.listening}
          onCheckedChange={(checked) => {
            setHud(setHudListening(hud, checked));
            setLastAction(checked ? "Listening on" : "Listening off (task unchanged)");
          }}
        />
      </Row>
      <Row label="Input mode" hint="fresh = new task; steer = adjust running task; continueLast = continue previous task.">
        <SegmentedControl
          aria-label="HUD input mode"
          value={hud.inputMode}
          onValueChange={(value) => {
            const mode = value as HudInputMode;
            setHud(setHudInputMode(hud, mode));
            setLastAction(`Input mode → ${INPUT_LABELS[mode]}`);
          }}
          items={HUD_INPUT_MODES.map((mode) => ({ value: mode, label: INPUT_LABELS[mode] }))}
        />
      </Row>
      <Row
        label="Scale (70–160%, step 10%)"
        hint="⌘= / ⌘+ zoom in, ⌘− zoom out, ⌘0 reset to 100%, ⌘N new task. Drag threshold is 3pt."
      >
        <span className="gd-mono" data-testid="hud-scale">
          {hud.scalePercent}%
        </span>
        <Slider
          aria-label="HUD scale percent"
          value={hud.scalePercent}
          min={HUD_SCALE_MIN}
          max={HUD_SCALE_MAX}
          step={HUD_SCALE_STEP}
          onValueChange={(value) => {
            setHud(setHudScale(hud, value));
            setLastAction(`Scale → ${value}%`);
          }}
          style={{ width: 130 }}
        />
        <Button size="sm" variant="glass" onClick={() => simulateShortcut("-")}>
          ⌘−
        </Button>
        <Button size="sm" variant="glass" onClick={() => simulateShortcut("0")}>
          ⌘0
        </Button>
        <Button size="sm" variant="glass" onClick={() => simulateShortcut("+")}>
          ⌘+
        </Button>
        <Button size="sm" variant="glass" onClick={() => simulateShortcut("n")}>
          ⌘N
        </Button>
      </Row>
      <Row
        label="Focus & outside click"
        hint="Only a deliberate click takes key; clicking outside closes the HUD only when idle."
      >
        <Button size="sm" variant="glass" onClick={() => setHud(focusHudOnClick(hud))}>
          Click HUD
        </Button>
        <Button size="sm" variant="glass" onClick={() => setHud(blurHud(hud))}>
          Blur
        </Button>
        <Button size="sm" variant="glass" onClick={() => setHud(outsideClickHud(hud))}>
          Outside click
        </Button>
        {!hud.visible ? (
          <Button size="sm" variant="filled" onClick={() => setHud(reopenHud(hud))}>
            Reopen
          </Button>
        ) : null}
        <StatusPill tone={hud.focusedKey ? "ok" : "neutral"}>
          {hud.focusedKey ? "key captured" : "not key"}
        </StatusPill>
      </Row>
      <Row
        label="HUD Esc order"
        hint="stop listening → stop run → close. A second Esc within 1s triggers killAll; injected events are ignored."
      >
        <Button size="sm" variant="glass" onClick={handleHudEsc}>
          HUD Esc
        </Button>
        <StatusPill tone={canCloseOnOutsideClick(hud.phase) ? "ok" : "neutral"}>
          {canCloseOnOutsideClick(hud.phase) ? "outside click closes" : "outside click ignored"}
        </StatusPill>
      </Row>
      <Notice tone="info">{lastAction}</Notice>
    </Card>
  );
}
