import { useMemo, useState, type ReactNode } from "react";
import { SearchField } from "glisse";
import { Card, EmptyState, StatusPill } from "../components/ui";
import type { SettingsPanelProps } from "../components/settings/types";
import {
  GeneralPanel,
  SafetyPrivacyPanel,
  ShortcutsPanel,
  VoicePanel,
} from "../components/settings/SettingsPanelsA";
import {
  AboutSummaryPanel,
  ModelOutputPanel,
  PermissionsSummaryPanel,
  PointPanel,
  WindowsPanel,
} from "../components/settings/SettingsPanelsB";
import { HelperLifecyclePanel } from "../components/helper/HelperLifecyclePanel";
import { ProviderByokPanel } from "../components/settings/ProviderByokPanel";
import { MemorySettingsPanel } from "../components/settings/MemorySettingsPanel";
import { TraceSettingsPanel } from "../components/settings/TraceSettingsPanel";
import { BrowserSettingsPanel } from "../components/settings/BrowserSettingsPanel";
import { ConnectedAgentsPanel } from "../components/settings/ConnectedAgentsPanel";
import { SkillsSettingsPanel } from "../components/settings/SkillsSettingsPanel";
import { ServicePanel, SupportPanel } from "../components/settings/ServiceSupportPanels";
import { useI18n } from "../hooks/useI18n";
import type { MessageKey } from "../lib/i18n";

interface SectionDef {
  id: string;
  titleKey: MessageKey;
  keywords: string;
  panel: (props: SettingsPanelProps) => ReactNode;
}

const HelperProcessSettingsPanel = (props: SettingsPanelProps) => (
  <HelperLifecyclePanel onChanged={props.backend.refreshAll} />
);

const ProviderByokSettingsPanel = () => <ProviderByokPanel />;

const SECTIONS: SectionDef[] = [
  { id: "general", titleKey: "settings.section.general", keywords: "language theme onboarding consent dark light yuyan zhuti", panel: GeneralPanel },
  { id: "safety", titleKey: "settings.section.safety", keywords: "confirmation countdown manualOnly private capture model visible sharingType", panel: SafetyPrivacyPanel },
  { id: "voice", titleKey: "settings.section.voice", keywords: "voice key fn option command pause STABLE noise PTT", panel: VoicePanel },
  { id: "skills", titleKey: "settings.section.skills", keywords: "skill playbook trigger plugins markdown local synced manifest", panel: () => <SkillsSettingsPanel /> },
  { id: "shortcuts", titleKey: "settings.section.shortcuts", keywords: "esc mac shortcut hud scale new task", panel: ShortcutsPanel },
  { id: "point", titleKey: "settings.section.point", keywords: "point ring fade marker overlay", panel: PointPanel },
  { id: "windows", titleKey: "settings.section.windows", keywords: "native windows panel hud draw overlay point taskboard output click-through nspanel", panel: WindowsPanel },
  { id: "helper", titleKey: "settings.section.helper", keywords: "helper socket start stop tcc accessibility screen recording input monitoring lifecycle token", panel: HelperProcessSettingsPanel },
  { id: "byok", titleKey: "settings.section.byok", keywords: "byok provider api key key env base url model config.json config validate reload", panel: ProviderByokSettingsPanel },
  { id: "model", titleKey: "settings.section.model", keywords: "model output card timeout helper relay byok provider recipients", panel: ModelOutputPanel },
  { id: "connectedAgents", titleKey: "settings.section.connectedAgents", keywords: "agent claude codex opencode deepseek workbuddy cursor mcp client preset prompt", panel: () => <ConnectedAgentsPanel /> },
  { id: "permissions", titleKey: "settings.section.permissions", keywords: "accessibility screen recording microphone input monitoring tcc karabiner driver", panel: PermissionsSummaryPanel },
  { id: "memory", titleKey: "settings.section.memory", keywords: "memory fastbrain sqlite ttl quota gc clear tasks files history blobs", panel: () => <MemorySettingsPanel /> },
  { id: "browsers", titleKey: "settings.section.browsers", keywords: "browser chrome chromium edge brave arc safari cdp browser control mcp grant", panel: () => <BrowserSettingsPanel /> },
  { id: "traces", titleKey: "settings.section.historyTraces", keywords: "history traces logs jsonl redacted local diagnostics", panel: () => <TraceSettingsPanel /> },
  { id: "service", titleKey: "settings.section.service", keywords: "service helper relay session tauri commands probes status", panel: ServicePanel },
  { id: "support", titleKey: "settings.section.support", keywords: "support diagnostics local copy log privacy telemetry", panel: SupportPanel },
  { id: "about", titleKey: "settings.section.about", keywords: "version diagnostics telemetry logs", panel: AboutSummaryPanel },
];

export type SettingsScreenProps = SettingsPanelProps & { resumeNotice?: boolean };

export function SettingsScreen(props: SettingsScreenProps) {
  const { t, locale } = useI18n();
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const filtered = useMemo(() => {
    if (!needle) return SECTIONS;
    return SECTIONS.filter((section) =>
      `${t(section.titleKey)} ${section.titleKey} ${section.keywords}`.toLowerCase().includes(needle),
    );
  }, [needle, t, locale]);

  return (
    <div className="gd-grid">
      <div className="gd-grid-wide">
        <Card
          title={t("settings.title")}
          subtitle={t("settings.subtitle")}
          badge={<StatusPill tone="info">{t("settings.sectionCount", { filtered: filtered.length, total: SECTIONS.length })}</StatusPill>}
          testId="settings-screen"
        >
          <div style={{ maxWidth: 460 }}>
            <SearchField
              aria-label={t("settings.searchAria")}
              placeholder={t("settings.searchPlaceholder")}
              value={query}
              onValueChange={setQuery}
            />
          </div>
          <div className="gd-hint" style={{ marginTop: 8 }}>
            {t("settings.hint")}
          </div>

          <div className="gd-stack" style={{ marginTop: 14 }}>
            {filtered.length === 0 ? (
              <EmptyState>{t("settings.empty", { query })}</EmptyState>
            ) : (
              filtered.map((section) => {
                const title = t(section.titleKey);
                return (
                  <section key={section.id} aria-label={title} data-testid={`settings-section-${section.id}`}>
                    <div className="gd-card-title" style={{ marginBottom: 8 }}>
                      {title}
                    </div>
                    {section.panel(props)}
                  </section>
                );
              })
            )}
          </div>
        </Card>
      </div>
    </div>
  );
}
