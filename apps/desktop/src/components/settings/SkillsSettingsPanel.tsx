import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "glisse";
import { createBridge, isTauriRuntime, type BridgeSource } from "../../lib/bridge";
import {
  MOCK_SKILLS_SETTINGS_DETAIL,
  skillSourceLabelKey,
  skillsSettingsUnavailable,
  type SkillDetailView,
  type SkillsSettingsView,
} from "../../lib/skillsSettings";
import { Card, EmptyState, Notice, Row, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

interface PanelState {
  view: SkillsSettingsView;
  source: BridgeSource;
  loading: boolean;
  error: string | null;
  detail: SkillDetailView | null;
  detailLoadingId: string | null;
  detailError: string | null;
}

function emptyLiveView(): SkillsSettingsView {
  return {
    playbooks: { dir: "", exists: false, state: "missing", skills: [], errors: [], error: null },
    plugins: { dir: "", exists: false, state: "missing", plugins: [], error: null },
    catalog: { version: 0, coreEntries: 0, pluginActions: 0 },
    note: "",
  };
}

function initial(): PanelState {
  const live = isTauriRuntime();
  return {
    view: live
      ? emptyLiveView()
      : skillsSettingsUnavailable(MOCK_SKILLS_SETTINGS_DETAIL, "mock", "skills_settings_get"),
    source: live ? "tauri" : "mock",
    loading: true,
    error: null,
    detail: null,
    detailLoadingId: null,
    detailError: null,
  };
}

export interface SkillsSettingsContentProps {
  view: SkillsSettingsView;
  source: BridgeSource;
  loading: boolean;
  error: string | null;
  detail: SkillDetailView | null;
  detailLoadingId: string | null;
  detailError: string | null;
  onRefresh: () => void;
  onRead: (id: string) => void;
}

export function SkillsSettingsContent({
  view,
  source,
  loading,
  error,
  detail,
  detailLoadingId,
  detailError,
  onRefresh,
  onRead,
}: SkillsSettingsContentProps) {
  const { t } = useI18n();
  const live = source === "tauri";
  const booleanLabel = (value: boolean) => (value ? t("skills.yes") : t("skills.no"));
  return (
    <Card
      title={t("skills.title")}
      subtitle={t("skills.subtitle")}
      badge={
        <StatusPill tone={view.playbooks.state === "ok" ? "info" : live ? "warn" : "neutral"}>
          {!live
            ? t("common.mockPreview")
            : loading
              ? t("common.loading")
              : t("skills.badge", {
                  skills: view.playbooks.skills.length,
                  plugins: view.plugins.plugins.length,
                })}
        </StatusPill>
      }
      testId="skills-settings-panel"
    >
      {!live ? <Notice tone="warn">{MOCK_SKILLS_SETTINGS_DETAIL}</Notice> : null}
      {live && error ? <Notice tone="bad">{error}</Notice> : null}
      <div className="gd-toolbar-row" style={{ marginTop: 10, alignItems: "center", gap: 10 }}>
        <Button size="sm" variant="glass" loading={loading} disabled={loading} onClick={onRefresh}>
          {t("common.refreshStatus")}
        </Button>
      </div>

      <section aria-label={t("skills.playbooks")} style={{ marginTop: 12 }}>
        <div className="gd-card-title" style={{ marginBottom: 6 }}>
          {t("skills.playbooks")}
        </div>
        <div className="gd-hint">{t("skills.playbooksHint")}</div>
        {view.playbooks.dir ? (
          <div className="gd-hint gd-mono" style={{ marginTop: 4 }}>
            {t("skills.dir")}: {view.playbooks.dir}
          </div>
        ) : null}
        {view.playbooks.state === "missing" ? <Notice tone="info">{t("skills.missing")}</Notice> : null}
        {view.playbooks.error ? <Notice tone="bad">{view.playbooks.error}</Notice> : null}
        {view.playbooks.errors.length > 0 ? (
          <div className="gd-stack" style={{ marginTop: 8 }}>
            <div className="gd-hint">{t("skills.errors")}</div>
            {view.playbooks.errors.map((item, index) => (
              <div key={`${item.file}-${item.code}-${index}`} className="gd-task-row-top" data-testid="skill-error-row">
                <div className="gd-task-title gd-mono">{item.file}</div>
                <StatusPill tone="bad">{item.code}</StatusPill>
                <div className="gd-hint">{item.error}</div>
              </div>
            ))}
          </div>
        ) : null}
        {view.playbooks.skills.length === 0 ? (
          live ? (
            <EmptyState>{t("skills.empty")}</EmptyState>
          ) : null
        ) : (
          <div className="gd-stack" style={{ marginTop: 10 }} data-testid="skill-rows">
            {view.playbooks.skills.map((skill) => (
              <div
                key={skill.id}
                className="gd-preview-card"
                data-testid={`skill-row-${skill.id}`}
                data-overridden={String(skill.overridden)}
              >
                <div className="gd-task-row-top">
                  <div className="gd-task-title">{skill.name}</div>
                  <div className="gd-button-row">
                    <StatusPill tone="neutral">{t(skillSourceLabelKey(skill.source))}</StatusPill>
                    {skill.overridden ? <StatusPill tone="warn">{t("skills.overridden")}</StatusPill> : null}
                    <StatusPill tone="neutral">{t("skills.chars", { count: skill.chars })}</StatusPill>
                  </div>
                </div>
                {skill.description ? (
                  <div className="gd-hint" style={{ marginTop: 4 }}>
                    {skill.description}
                  </div>
                ) : null}
                <div className="gd-hint gd-mono" style={{ marginTop: 4 }}>
                  {t("skills.triggers")}: {skill.triggers.join(", ")}
                </div>
                <div className="gd-hint gd-mono" style={{ marginTop: 2 }}>
                  {skill.file}
                </div>
                <div className="gd-button-row" style={{ marginTop: 8 }}>
                  <Button
                    size="sm"
                    variant="glass"
                    loading={detailLoadingId === skill.id}
                    disabled={detailLoadingId === skill.id}
                    onClick={() => onRead(skill.id)}
                  >
                    {detailLoadingId === skill.id ? t("skills.reading") : t("skills.read")}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
        {detailError ? <Notice tone="bad">{t("skills.detailError", { error: detailError })}</Notice> : null}
        {detail ? (
          <div className="gd-preview-card" style={{ marginTop: 10 }} data-testid="skill-detail">
            <div className="gd-task-row-top">
              <div className="gd-task-title">{t("skills.detail")}: {detail.name}</div>
              <StatusPill tone="neutral">{t(skillSourceLabelKey(detail.source))}</StatusPill>
            </div>
            {detail.description ? (
              <div className="gd-hint" style={{ marginTop: 4 }}>
                {detail.description}
              </div>
            ) : null}
            <div className="gd-hint gd-mono" style={{ marginTop: 4 }}>
              {detail.file} · {t("skills.chars", { count: detail.chars })}
            </div>
            {detail.truncated ? <Notice tone="info">{t("skills.truncated")}</Notice> : null}
            <pre
              className="gd-hint gd-mono"
              style={{ whiteSpace: "pre-wrap", maxHeight: 260, overflow: "auto", marginTop: 6 }}
            >
              {detail.body}
            </pre>
          </div>
        ) : null}
      </section>

      <section aria-label={t("skills.plugins")} style={{ marginTop: 14 }}>
        <div className="gd-card-title" style={{ marginBottom: 6 }}>
          {t("skills.plugins")}
        </div>
        <div className="gd-hint">{t("skills.pluginsHint")}</div>
        {view.plugins.dir ? (
          <div className="gd-hint gd-mono" style={{ marginTop: 4 }}>
            {t("skills.dir")}: {view.plugins.dir}
          </div>
        ) : null}
        {view.plugins.state === "missing" ? <Notice tone="info">{t("skills.missing")}</Notice> : null}
        {view.plugins.error ? <Notice tone="bad">{view.plugins.error}</Notice> : null}
        {view.plugins.plugins.length > 0 ? (
          <div className="gd-stack" style={{ marginTop: 10 }} data-testid="plugin-rows">
            {view.plugins.plugins.map((plugin) => (
              <div
                key={plugin.dirName}
                className="gd-preview-card"
                data-testid={`plugin-row-${plugin.dirName}`}
                data-valid={String(plugin.valid)}
              >
                <div className="gd-task-row-top">
                  <div className="gd-task-title">{plugin.name ?? plugin.dirName}</div>
                  <div className="gd-button-row">
                    <StatusPill tone={plugin.valid ? "ok" : "bad"}>
                      {plugin.valid ? (plugin.id ?? plugin.dirName) : t("skills.pluginInvalid")}
                    </StatusPill>
                    {plugin.version ? <StatusPill tone="neutral">{plugin.version}</StatusPill> : null}
                    {plugin.license ? <StatusPill tone="neutral">{plugin.license}</StatusPill> : null}
                  </div>
                </div>
                {plugin.error ? (
                  <div className="gd-stack" style={{ marginTop: 4 }}>
                    {plugin.errorCode ? <StatusPill tone="bad">{plugin.errorCode}</StatusPill> : null}
                    <div className="gd-hint">{plugin.error}</div>
                  </div>
                ) : null}
                {plugin.actions.length > 0 ? (
                  <div style={{ marginTop: 6 }}>
                    <div className="gd-hint">{t("skills.pluginActions")}</div>
                    <ul className="gd-hint" style={{ margin: "4px 0 0 18px", padding: 0 }}>
                      {plugin.actions.map((action) => (
                        <li key={action.id}>
                          <span className="gd-mono">{action.id}</span> — {action.summary}{" "}
                          {action.mutating ? (
                            <StatusPill tone="warn">{t("skills.pluginActionMutating")}</StatusPill>
                          ) : null}
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}
                {plugin.permissions ? (
                  <div className="gd-hint" style={{ marginTop: 6 }}>
                    {t("skills.permissions")}:{" "}
                    {t("skills.permissionsApps", {
                      apps: plugin.permissions.apps.length > 0 ? plugin.permissions.apps.join(", ") : "—",
                    })}{" "}
                    ·{" "}
                    {t("skills.permissionsSummary", {
                      foreground: booleanLabel(plugin.permissions.needsForeground),
                      writesFiles: booleanLabel(plugin.permissions.writesFiles),
                      network: booleanLabel(plugin.permissions.network),
                    })}
                  </div>
                ) : null}
              </div>
            ))}
          </div>
        ) : live && view.plugins.state === "ok" ? (
          <EmptyState>{t("skills.empty")}</EmptyState>
        ) : null}
      </section>

      <Row label={t("skills.catalog")} hint={t("skills.catalogNote")}>
        <StatusPill tone="neutral">
          {t("skills.catalogSummary", {
            version: view.catalog.version,
            core: view.catalog.coreEntries,
            actions: view.catalog.pluginActions,
          })}
        </StatusPill>
      </Row>
      <div className="gd-hint" style={{ marginTop: 10 }}>
        {t("skills.limitation")}
      </div>
      {view.note ? (
        <div className="gd-hint gd-mono" style={{ marginTop: 6 }}>
          {view.note}
        </div>
      ) : null}
    </Card>
  );
}

export function SkillsSettingsPanel() {
  const [state, setState] = useState<PanelState>(initial);
  const mounted = useRef(true);
  const requestSeq = useRef(0);
  const readSeq = useRef(0);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const refresh = useCallback(async () => {
    const seq = ++requestSeq.current;
    setState((prev) => ({ ...prev, loading: true, error: null }));
    const result = await createBridge().getSkillsSettings();
    if (!mounted.current || seq !== requestSeq.current) return;
    setState((prev) => ({
      ...prev,
      view: result.data,
      source: result.source,
      loading: false,
      error: result.error ?? result.data.playbooks.error ?? result.data.plugins.error ?? null,
    }));
  }, []);

  const read = useCallback(async (id: string) => {
    const seq = ++readSeq.current;
    setState((prev) => ({ ...prev, detailLoadingId: id, detailError: null }));
    const result = await createBridge().readSkill(id);
    if (!mounted.current || seq !== readSeq.current) return;
    setState((prev) => ({
      ...prev,
      detail: result.data ?? prev.detail,
      detailLoadingId: null,
      detailError: result.error ?? null,
    }));
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  return (
    <SkillsSettingsContent
      view={state.view}
      source={state.source}
      loading={state.loading}
      error={state.error}
      detail={state.detail}
      detailLoadingId={state.detailLoadingId}
      detailError={state.detailError}
      onRefresh={() => void refresh()}
      onRead={(id) => void read(id)}
    />
  );
}
