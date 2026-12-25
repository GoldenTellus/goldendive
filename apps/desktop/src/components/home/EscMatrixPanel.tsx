import { useState } from "react";
import { Button, Switch } from "glisse";
import { Card, DemoBanner, Notice, StatusPill } from "../ui";
import {
  DOUBLE_ESC_WINDOW_MS,
  HUD_ESC_ORDER,
  KILL_ALL_EFFECTS,
  createEscRuntime,
  createEscState,
  pressEsc,
  type EscAction,
  type EscContext,
  type EscRuntime,
  type EscState,
} from "../../lib/esc";

function initialScenario(): { runtime: EscRuntime; state: EscState } {
  return {
    runtime: createEscRuntime({ listening: true, speechActive: true, inkCount: 2, runActive: true, hudOpen: true, label: "working" }),
    state: createEscState(),
  };
}

function labelToggle(label: string, checked: boolean, onChange: (checked: boolean) => void) {
  return (
    <span className="gd-inline-switch">
      <Switch aria-label={label} checked={checked} onCheckedChange={onChange} />
      {label}
    </span>
  );
}

export function EscMatrixPanel() {
  const [scenario, setScenario] = useState(initialScenario);
  const [last, setLast] = useState<{ action: EscAction; swallow: boolean; killAll: boolean; context: EscContext | "injected" } | null>(null);

  const { runtime, state } = scenario;

  function updateRuntime(patch: Partial<EscRuntime>) {
    setScenario((prev) => ({ ...prev, runtime: { ...prev.runtime, ...patch } }));
  }

  function applyResult(context: EscContext | "injected", result: ReturnType<typeof pressEsc>) {
    setScenario({ runtime: result.runtime, state: result.killAll || context === "confirm" ? createEscState() : result.state });
    setLast({ action: result.action, swallow: result.swallow, killAll: result.killAll, context });
  }

  function press(context: EscContext, injected = false) {
    const result = pressEsc(state, context, runtime, Date.now(), { trusted: !injected });
    applyResult(injected ? "injected" : context, result);
  }

  function simulateDouble(context: "global" | "hud") {
    const t = Date.now();
    const first = pressEsc(state, context, runtime, t);
    const second = pressEsc(first.state, context, first.runtime, t + 200);
    applyResult(context, second);
  }

  function reset() {
    setScenario(initialScenario());
    setLast(null);
  }

  return (
    <Card
      title="Esc matrix"
      subtitle={`Single vs double within ${DOUBLE_ESC_WINDOW_MS}ms (killAll), confirm deny, field ownership`}
      badge={<StatusPill tone="neutral">global · hud · confirm · field</StatusPill>}
      testId="esc-matrix"
    >
      <DemoBanner>
        Local demo runtime; native non-key panel Esc reporting is not wired in this shell.
      </DemoBanner>
      <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
        {labelToggle("Listening", runtime.listening, (checked) => updateRuntime({ listening: checked }))}
        {labelToggle("Run active", runtime.runActive, (checked) => updateRuntime({ runActive: checked }))}
        {labelToggle("HUD open", runtime.hudOpen, (checked) => updateRuntime({ hudOpen: checked }))}
        {labelToggle("Approval pending", runtime.approvalPending, (checked) => updateRuntime({ approvalPending: checked }))}
        {labelToggle("Capture active", runtime.captureActive, (checked) => updateRuntime({ captureActive: checked }))}
        {labelToggle("Speech + ink", runtime.speechActive, (checked) => updateRuntime({ speechActive: checked, inkCount: checked ? 2 : 0 }))}
      </div>
      <div className="gd-button-row">
        <Button size="sm" variant="filled" onClick={() => press("global")}>
          Press Esc (global)
        </Button>
        <Button size="sm" variant="glass" onClick={() => press("hud")}>
          Press Esc (HUD)
        </Button>
        <Button size="sm" variant="glass" onClick={() => press("confirm")}>
          Press Esc (confirm)
        </Button>
        <Button size="sm" variant="glass" onClick={() => press("textInput")}>
          Press Esc (text field)
        </Button>
        <Button size="sm" variant="glass" onClick={() => press("global", true)}>
          Injected Esc (ignored)
        </Button>
        <Button size="sm" variant="glass" onClick={() => simulateDouble("global")}>
          Double Esc (global)
        </Button>
        <Button size="sm" variant="glass" onClick={() => simulateDouble("hud")}>
          Double Esc (HUD)
        </Button>
        <Button size="sm" variant="glass" onClick={reset}>
          Reset scenario
        </Button>
      </div>
      <div style={{ marginTop: 12 }} className="gd-kv-grid">
        <div className="gd-field-value" data-testid="esc-last-action">
          <div className="gd-field-label">Last action</div>
          <div className="gd-field-content">
            {last ? (
              <>
                <span className="gd-mono">{last.context}</span> → <strong>{last.action}</strong>
                {last.killAll ? " (killAll)" : ""}
              </>
            ) : (
              "Ready — press Esc"
            )}
          </div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">Swallow key</div>
          <div className="gd-field-content">{last ? (last.swallow ? "yes (confirm only)" : "no") : "—"}</div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">Runtime state</div>
          <div className="gd-field-content gd-mono">
            listen={String(runtime.listening)} paused={String(runtime.listeningPaused)} run={String(runtime.runActive)}{" "}
            approval={String(runtime.approvalPending)} capture={String(runtime.captureActive)}{" "}
            hud={String(runtime.hudOpen)} speech={String(runtime.speechActive)} ink={runtime.inkCount} label={runtime.label}
          </div>
        </div>
      </div>
      <div className="gd-hint" style={{ marginTop: 10 }}>
        Single user Esc: stop speech + clear ink (not swallowed; does not stop listening or the task). Double within 1s:
        killAll — {KILL_ALL_EFFECTS.join(" · ")}. Confirm Esc = deny. Text input/dialog owns Esc. HUD order:{" "}
        {HUD_ESC_ORDER.join(" → ")}. Injected events are ignored.
      </div>
      {last?.killAll ? (
        <Notice tone="warn">killAll: task/approval/capture stopped, label → paused, live voice → listeningPaused.</Notice>
      ) : null}
      {last && last.action === "stopSpeechClearInk" ? (
        <Notice tone="info">Single Esc cleared speech/ink only; listening and task remain unchanged.</Notice>
      ) : null}
    </Card>
  );
}
