import { Button } from "glisse";
import { Notice, StatusPill } from "../ui";
import type { OnboardingState } from "../../lib/onboarding";
import { canComplete, completeOnboarding, evaluateConsent } from "../../lib/onboarding";

const SHORTCUT_ROWS = [
  ["Esc (single)", "Stop speech + clear ink; does not stop listening or the task"],
  ["Esc twice within 1s", "killAll: stop task/approval/capture, label → paused, live voice → listeningPaused"],
  ["Esc (confirm)", "Deny; Return = default cancel; “Allow once” has no Return shortcut"],
  ["Esc (HUD)", "Stop listening → stop run → close HUD"],
  ["⌘N", "New task in HUD"],
  ["⌘= / ⌘+ / ⌘− / ⌘0", "HUD scale 70–160% in 10% steps / reset to 100%"],
  ["Drag ≥3pt", "HUD drag; shorter movement is a click and takes key"],
];

export function ShortcutsStep({
  state,
  onChange,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
}) {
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
        <table className="gd-table" aria-label="Shortcut and safety reference">
          <thead>
            <tr>
              <th>Input</th>
              <th>Behavior</th>
            </tr>
          </thead>
          <tbody>
            {SHORTCUT_ROWS.map(([keys, behavior]) => (
              <tr key={keys}>
                <td>
                  <span className="gd-mono">{keys}</span>
                </td>
                <td>{behavior}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="gd-field-value">
        <div className="gd-field-label">Completion requirements</div>
        <div className="gd-field-content">
          <div>
            Consent covering current recipients:{" "}
            <StatusPill tone={consent.valid ? "ok" : "bad"}>{consent.valid ? "valid" : consent.reason}</StatusPill>
          </div>
          <div style={{ marginTop: 5 }}>
            Required gates seen:{" "}
            <StatusPill tone={check.ok ? "ok" : "warn"}>{check.ok ? "consent + permissions" : "incomplete"}</StatusPill>
          </div>
        </div>
      </div>

      {completed ? (
        <Notice tone="ok">
          Onboarding complete at {state.completedAt}. Consent is recorded for{" "}
          {consent.recipients.length || 0} external recipient(s). Session/frame capture remains blocked until the real
          backend session is wired, and Rust/SafetyGate stays authoritative.
        </Notice>
      ) : (
        <div className="gd-stack">
          {!check.ok ? (
            <Notice tone="warn">
              Cannot finish yet: {check.reasons.join("; ")}. Go back to the required gates to complete them.
            </Notice>
          ) : (
            <Notice tone="info">
              All gates are satisfied. Finishing saves completion locally; consent remains tied to the current recipient
              set and any later recipient change requires re-consent.
            </Notice>
          )}
          <div className="gd-button-row">
            <Button variant="filled" onClick={finish} disabled={!check.ok} data-testid="finish-onboarding">
              Finish onboarding
            </Button>
            <span className="gd-hint">Progress is saved on every page; restarting never implies consent.</span>
          </div>
        </div>
      )}
    </div>
  );
}
