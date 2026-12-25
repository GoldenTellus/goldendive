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
import { useI18n } from "../../hooks/useI18n";

const INPUT_LABEL_KEYS: Record<HudInputMode, "hud.input.fresh" | "hud.input.steer" | "hud.input.continueLast"> = {
  fresh: "hud.input.fresh",
  steer: "hud.input.steer",
  continueLast: "hud.input.continueLast",
};

const PHASE_LABEL_KEYS: Record<HudPhase, "hud.phase.idle" | "hud.phase.running" | "hud.phase.queued" | "hud.phase.finished" | "hud.phase.failed"> = {
  idle: "hud.phase.idle",
  running: "hud.phase.running",
  queued: "hud.phase.queued",
  finished: "hud.phase.finished",
  failed: "hud.phase.failed",
};

export function HudPanel() {
  const { t } = useI18n();
  const [hud, setHud] = useState<HudState>(() => createHudState());
  const [escState, setEscState] = useState(createEscState);
  const [lastAction, setLastAction] = useState(() => t("hud.lastInitial"));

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
      title={t("hud.title")}
      subtitle={t("hud.subtitle")}
      badge={<StatusPill tone="info">floating · {spec.keyPolicy}</StatusPill>}
      testId="hud-panel"
    >
      <DemoBanner>
        {t("hud.demoBanner", { sharing: probe.sharing, label: probe.label })}
      </DemoBanner>
      <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
        <SegmentedControl
          aria-label={t("hud.phaseAria")}
          value={hud.phase}
          onValueChange={(value) => {
            setHud(setHudPhase(hud, value as HudPhase));
            setLastAction(`Run phase → ${value}`);
          }}
          items={HUD_PHASES.map((phase) => ({ value: phase, label: t(PHASE_LABEL_KEYS[phase]) }))}
        />
        <StatusPill tone={isHudPhaseActive(hud.phase) ? "info" : "neutral"}>
          {hud.visible ? t("common.visible") : t("common.hidden")}
        </StatusPill>
        {hud.listeningPaused ? <StatusPill tone="warn">{t("hud.listeningPaused")}</StatusPill> : null}
      </div>

      <Row label={t("hud.listening")} hint="Listening is independent from the run phase (running/queued/idle/finished/failed).">
        <Switch
          aria-label="HUD listening"
          checked={hud.listening}
          onCheckedChange={(checked) => {
            setHud(setHudListening(hud, checked));
            setLastAction(checked ? t("hud.listeningOn") : t("hud.listeningOff"));
          }}
        />
      </Row>
      <Row label={t("hud.inputMode")} hint="fresh = new task; steer = adjust running task; continueLast = continue previous task.">
        <SegmentedControl
          aria-label="HUD input mode"
          value={hud.inputMode}
          onValueChange={(value) => {
            const mode = value as HudInputMode;
            setHud(setHudInputMode(hud, mode));
            setLastAction(`Input mode → ${t(INPUT_LABEL_KEYS[mode])}`);
          }}
          items={HUD_INPUT_MODES.map((mode) => ({ value: mode, label: t(INPUT_LABEL_KEYS[mode]) }))}
        />
      </Row>
      <Row
        label={t("hud.scale")}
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
        label={t("hud.focus")}
        hint="Only a deliberate click takes key; clicking outside closes the HUD only when idle."
      >
        <Button size="sm" variant="glass" onClick={() => setHud(focusHudOnClick(hud))}>
          {t("hud.clickHud")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => setHud(blurHud(hud))}>
          {t("hud.blur")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => setHud(outsideClickHud(hud))}>
          {t("hud.outsideClick")}
        </Button>
        {!hud.visible ? (
          <Button size="sm" variant="filled" onClick={() => setHud(reopenHud(hud))}>
            {t("hud.reopen")}
          </Button>
        ) : null}
        <StatusPill tone={hud.focusedKey ? "ok" : "neutral"}>
          {hud.focusedKey ? t("hud.keyCaptured") : t("hud.notKey")}
        </StatusPill>
      </Row>
      <Row
        label={t("hud.escOrder")}
        hint="stop listening → stop run → close. A second Esc within 1s triggers killAll; injected events are ignored."
      >
        <Button size="sm" variant="glass" onClick={handleHudEsc}>
          {t("hud.escButton")}
        </Button>
        <StatusPill tone={canCloseOnOutsideClick(hud.phase) ? "ok" : "neutral"}>
          {canCloseOnOutsideClick(hud.phase) ? t("hud.outsideCloses") : t("hud.outsideIgnored")}
        </StatusPill>
      </Row>
      <Notice tone="info">{lastAction}</Notice>
    </Card>
  );
}
