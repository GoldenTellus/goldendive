import { useState } from "react";
import { Button, Switch } from "glisse";
import { Card, DemoBanner, Notice, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";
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
  const { t } = useI18n();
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
      title={t("esc.title")}
      subtitle={t("esc.subtitle", { window: DOUBLE_ESC_WINDOW_MS })}
      badge={<StatusPill tone="neutral">global · hud · confirm · field</StatusPill>}
      testId="esc-matrix"
    >
      <DemoBanner>{t("esc.demoBanner")}</DemoBanner>
      <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
        {labelToggle(t("esc.listening"), runtime.listening, (checked) => updateRuntime({ listening: checked }))}
        {labelToggle(t("esc.runActive"), runtime.runActive, (checked) => updateRuntime({ runActive: checked }))}
        {labelToggle(t("esc.hudOpen"), runtime.hudOpen, (checked) => updateRuntime({ hudOpen: checked }))}
        {labelToggle(t("esc.approvalPending"), runtime.approvalPending, (checked) => updateRuntime({ approvalPending: checked }))}
        {labelToggle(t("esc.captureActive"), runtime.captureActive, (checked) => updateRuntime({ captureActive: checked }))}
        {labelToggle(t("esc.speechInk"), runtime.speechActive, (checked) => updateRuntime({ speechActive: checked, inkCount: checked ? 2 : 0 }))}
      </div>
      <div className="gd-button-row">
        <Button size="sm" variant="filled" onClick={() => press("global")}>
          {t("esc.pressGlobal")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => press("hud")}>
          {t("esc.pressHud")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => press("confirm")}>
          {t("esc.pressConfirm")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => press("textInput")}>
          {t("esc.pressText")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => press("global", true)}>
          {t("esc.injected")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => simulateDouble("global")}>
          {t("esc.doubleGlobal")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => simulateDouble("hud")}>
          {t("esc.doubleHud")}
        </Button>
        <Button size="sm" variant="glass" onClick={reset}>
          {t("esc.reset")}
        </Button>
      </div>
      <div style={{ marginTop: 12 }} className="gd-kv-grid">
        <div className="gd-field-value" data-testid="esc-last-action">
          <div className="gd-field-label">{t("esc.lastAction")}</div>
          <div className="gd-field-content">
            {last ? (
              <>
                <span className="gd-mono">{last.context}</span> → <strong>{last.action}</strong>
                {last.killAll ? " (killAll)" : ""}
              </>
            ) : (
              t("esc.ready")
            )}
          </div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">{t("esc.swallow")}</div>
          <div className="gd-field-content">
            {last ? (last.swallow ? t("esc.swallowYes") : t("esc.swallowNo")) : "—"}
          </div>
        </div>
        <div className="gd-field-value">
          <div className="gd-field-label">{t("esc.runtime")}</div>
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
        <Notice tone="warn">{t("esc.killAllNotice")}</Notice>
      ) : null}
      {last && last.action === "stopSpeechClearInk" ? (
        <Notice tone="info">{t("esc.singleNotice")}</Notice>
      ) : null}
    </Card>
  );
}
