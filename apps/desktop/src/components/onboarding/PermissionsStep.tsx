import { Checkbox } from "glisse";
import type { BackendSnapshot } from "../../hooks/useBackend";
import type { OnboardingState } from "../../lib/onboarding";
import { setPermissionsReviewed } from "../../lib/onboarding";
import { Notice } from "../ui";
import { PermissionsPanel } from "../permissions/PermissionsPanel";
import { useI18n } from "../../hooks/useI18n";

export function PermissionsStep({
  state,
  onChange,
  backend,
}: {
  state: OnboardingState;
  onChange: (next: OnboardingState) => void;
  backend: BackendSnapshot;
}) {
  const { t } = useI18n();
  return (
    <div className="gd-stack">
      <Notice tone={state.permissionsReviewed ? "ok" : "warn"}>{t("permsStep.notice")}</Notice>
      <PermissionsPanel backend={backend} />
      <div className="gd-field-value">
        <label className="gd-inline-switch" style={{ alignItems: "flex-start" }}>
          <Checkbox
            aria-label={t("permsStep.checkboxAria")}
            checked={state.permissionsReviewed}
            onCheckedChange={(value) => onChange(setPermissionsReviewed(state, Boolean(value)))}
          />
          <span>{t("permsStep.checkbox")}</span>
        </label>
      </div>
    </div>
  );
}
