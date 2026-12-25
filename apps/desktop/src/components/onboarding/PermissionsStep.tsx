import { Checkbox } from "glisse";
import type { BackendSnapshot } from "../../hooks/useBackend";
import type { OnboardingState } from "../../lib/onboarding";
import { setPermissionsReviewed } from "../../lib/onboarding";
import { Notice } from "../ui";
import { PermissionsPanel } from "../permissions/PermissionsPanel";

export function PermissionsStep({
  state,
  onChange,
  backend,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
  backend: BackendSnapshot;
}) {
  return (
    <div className="gd-stack">
      <Notice tone={state.permissionsReviewed ? "ok" : "warn"}>
        Required gate: refresh the read-only status, read the four TCC owner steps (Accessibility → Screen Recording →
        Microphone → Input Monitoring) and the driver extension note, then mark this gate reviewed. Reviewing does not
        grant permissions — you can complete it now and grant them later in System Settings.
      </Notice>
      <PermissionsPanel backend={backend} />
      <div className="gd-field-value">
        <label className="gd-inline-switch" style={{ alignItems: "flex-start" }}>
          <Checkbox
            aria-label="I reviewed the permissions gate"
            checked={state.permissionsReviewed}
            onCheckedChange={(value) => onChange(setPermissionsReviewed(state, Boolean(value)))}
          />
          <span>
            I have reviewed the permission steps and driver extension guidance for this Mac. I understand this shell
            never opens permission prompts, installs drivers, or runs tccutil.
          </span>
        </label>
      </div>
    </div>
  );
}
