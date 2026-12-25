import { Notice } from "../ui";

export function WelcomeStep() {
  return (
    <div className="gd-stack">
      <p style={{ margin: 0 }}>
        Welcome to <strong>goldendive 1.0</strong>. This shell sets up the desktop experience: onboarding and consent,
        permissions, HUD/confirm/overlay behavior, task and history views, and diagnostics.
      </p>
      <div className="gd-field-value">
        <div className="gd-field-label">What is real in this shell</div>
        <div className="gd-field-content">
          The React/Glisse UI, the consent and onboarding state machine (persisted locally), and read-only macOS
          permission preflight from the Tauri backend. Nothing touches system permissions, drivers or TCC settings.
        </div>
      </div>
      <div className="gd-field-value">
        <div className="gd-field-label">What is still mocked / stubbed</div>
        <div className="gd-field-content">
          Backend status, helper health, relay state, task/history data and panel/window creation are stubs or in-memory
          demos clearly labeled in each screen. No live session exists in this shell.
        </div>
      </div>
      <Notice tone="warn">
        The next step is a required gate: you must read the first-use disclosure and explicitly consent before any session
        is created or any screen frame is captured. You can go back and review it at any time.
      </Notice>
    </div>
  );
}
