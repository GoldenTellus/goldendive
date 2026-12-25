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

interface SectionDef {
  id: string;
  title: string;
  keywords: string;
  panel: (props: SettingsPanelProps) => ReactNode;
}

const HelperProcessSettingsPanel = (props: SettingsPanelProps) => (
  <HelperLifecyclePanel onChanged={props.backend.refreshAll} />
);

const ProviderByokSettingsPanel = () => <ProviderByokPanel />;

const SECTIONS: SectionDef[] = [
  { id: "general", title: "General", keywords: "language theme onboarding consent dark", panel: GeneralPanel },
  { id: "safety", title: "Safety & Privacy", keywords: "confirmation countdown manualOnly private capture model visible sharingType", panel: SafetyPrivacyPanel },
  { id: "voice", title: "Voice", keywords: "voice key fn option command pause STABLE noise PTT", panel: VoicePanel },
  { id: "shortcuts", title: "Shortcuts", keywords: "esc mac shortcut hud scale new task", panel: ShortcutsPanel },
  { id: "point", title: "Point overlay", keywords: "point ring fade marker overlay", panel: PointPanel },
  { id: "windows", title: "Windows & panels", keywords: "native windows panel hud draw overlay point taskboard output click-through nspanel", panel: WindowsPanel },
  { id: "helper", title: "Helper process", keywords: "helper socket start stop tcc accessibility screen recording input monitoring lifecycle token", panel: HelperProcessSettingsPanel },
  { id: "byok", title: "BYOK Providers", keywords: "byok provider api key key env base url model config.json config validate reload", panel: ProviderByokSettingsPanel },
  { id: "model", title: "Model & Service", keywords: "model output card timeout helper relay byok provider recipients", panel: ModelOutputPanel },
  { id: "permissions", title: "Permissions", keywords: "accessibility screen recording microphone input monitoring tcc karabiner driver", panel: PermissionsSummaryPanel },
  { id: "about", title: "About", keywords: "version diagnostics telemetry logs", panel: AboutSummaryPanel },
];

export type SettingsScreenProps = SettingsPanelProps & { resumeNotice?: boolean };

export function SettingsScreen(props: SettingsScreenProps) {
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const filtered = useMemo(() => {
    if (!needle) return SECTIONS;
    return SECTIONS.filter((section) =>
      `${section.title} ${section.keywords}`.toLowerCase().includes(needle),
    );
  }, [needle]);

  return (
    <div className="gd-grid">
      <div className="gd-grid-wide">
        <Card
          title="Settings"
          subtitle="Shell settings persisted locally · search across implemented section titles and keywords"
          badge={<StatusPill tone="info">{filtered.length} of {SECTIONS.length} sections</StatusPill>}
          testId="settings-screen"
        >
          <div style={{ maxWidth: 460 }}>
            <SearchField
              aria-label="Search settings sections"
              placeholder="Search settings (e.g. confirmation, voice, point, permissions)"
              value={query}
              onValueChange={setQuery}
            />
          </div>
          <div className="gd-hint" style={{ marginTop: 8 }}>
            This shell implements the sections below. Remaining Settings panels from scope H-02 (Skills, Memory, Connected
            Agents, Service details, Browsers, History/Traces, Support, account/purchase removed) are pending; no placeholder
            toggles pretend to work.
          </div>

          <div className="gd-stack" style={{ marginTop: 14 }}>
            {filtered.length === 0 ? (
              <EmptyState>No settings sections match “{query}”.</EmptyState>
            ) : (
              filtered.map((section) => (
                <section key={section.id} aria-label={section.title} data-testid={`settings-section-${section.id}`}>
                  <div className="gd-card-title" style={{ marginBottom: 8 }}>
                    {section.title}
                  </div>
                  {section.panel(props)}
                </section>
              ))
            )}
          </div>
        </Card>
      </div>
    </div>
  );
}
