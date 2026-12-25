import { Notice } from "../ui";
import { useI18n } from "../../hooks/useI18n";

export function WelcomeStep() {
  const { t } = useI18n();
  return (
    <div className="gd-stack">
      <p style={{ margin: 0 }}>{t("welcome.body")}</p>
      <div className="gd-field-value">
        <div className="gd-field-label">{t("welcome.realLabel")}</div>
        <div className="gd-field-content">{t("welcome.realBody")}</div>
      </div>
      <div className="gd-field-value">
        <div className="gd-field-label">{t("welcome.mockLabel")}</div>
        <div className="gd-field-content">{t("welcome.mockBody")}</div>
      </div>
      <Notice tone="warn">{t("welcome.notice")}</Notice>
    </div>
  );
}
