import { Button } from "glisse";
import { Notice, StatusPill } from "../ui";
import type { OnboardingState } from "../../lib/onboarding";
import { canComplete, completeOnboarding, evaluateConsent } from "../../lib/onboarding";
import { useI18n } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

const SHORTCUT_ROWS: Array<[MessageKey, MessageKey]> = [
  ["shortcut.keys.escSingle", "shortcut.behavior.escSingle"],
  ["shortcut.keys.escDouble", "shortcut.behavior.escDouble"],
  ["shortcut.keys.escConfirm", "shortcut.behavior.escConfirm"],
  ["shortcut.keys.escHud", "shortcut.behavior.escHud"],
  ["shortcut.keys.cmdN", "shortcut.behavior.cmdN"],
  ["shortcut.keys.cmdZoom", "shortcut.behavior.cmdZoom"],
  ["shortcut.keys.drag", "shortcut.behavior.drag"],
];

export function ShortcutsStep({
  state,
  onChange,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
}) {
  const { t } = useI18n();
  const check = canComplete(state);
  const consent = evaluateConsent(state);
  const completed = state.completedAt !== null && check.ok;

  function finish() {
    const result = completeOnboarding(state);
    if (result.completed) onChange(result.state);
  }

  return (
    <div className="gd-stack">
      <div className="gd-table-wrap">
        <table className="gd-table" aria-label={t("shortcutsStep.tableAria")}>
          <thead>
            <tr>
              <th>{t("settings.shortcuts.input")}</th>
              <th>{t("settings.shortcuts.behavior")}</th>
            </tr>
          </thead>
          <tbody>
            {SHORTCUT_ROWS.map(([keys, behavior]) => (
              <tr key={keys}>
                <td>
                  <span className="gd-mono">{t(keys)}</span>
                </td>
                <td>{t(behavior)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="gd-field-value">
        <div className="gd-field-label">{t("shortcutsStep.completion")}</div>
        <div className="gd-field-content">
          <div>
            {t("shortcutsStep.consentReq")}{" "}
            <StatusPill tone={consent.valid ? "ok" : "bad"}>
              {consent.valid ? t("shortcutsStep.valid") : consent.reason}
            </StatusPill>
          </div>
          <div style={{ marginTop: 5 }}>
            {t("shortcutsStep.gates")}{" "}
            <StatusPill tone={check.ok ? "ok" : "warn"}>
              {check.ok ? t("shortcutsStep.gatesValue") : t("shortcutsStep.incomplete")}
            </StatusPill>
          </div>
        </div>
      </div>

      {completed ? (
        <Notice tone="ok">
          {t("shortcutsStep.complete", {
            at: state.completedAt ?? "",
            count: consent.recipients.length || 0,
          })}
        </Notice>
      ) : (
        <div className="gd-stack">
          {!check.ok ? (
            <Notice tone="warn">{t("shortcutsStep.cannotFinish", { reasons: check.reasons.join("; ") })}</Notice>
          ) : (
            <Notice tone="info">{t("shortcutsStep.allGates")}</Notice>
          )}
          <div className="gd-button-row">
            <Button variant="filled" onClick={finish} disabled={!check.ok} data-testid="finish-onboarding">
              {t("shortcutsStep.finish")}
            </Button>
            <span className="gd-hint">{t("shortcutsStep.progressHint")}</span>
          </div>
        </div>
      )}
    </div>
  );
}
