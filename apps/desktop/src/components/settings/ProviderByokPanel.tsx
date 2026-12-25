import { useEffect, useState } from "react";
import { Button, Select } from "glisse";
import { EmptyState, Notice, Row, StatusPill } from "../ui";
import { RefreshIcon } from "../icons";
import { useI18n } from "../../hooks/useI18n";
import { useProviderConfig } from "../../hooks/useProviderConfig";
import {
  draftToProviderConfigInput,
  emptyProviderDraft,
  keyPresenceForDraft,
  providerConfigToDraft,
  providerDraftEquals,
  PROVIDER_CONFIG_NOTE,
  type ProviderConfigView,
  type ProviderDraftEntry,
} from "../../lib/providerConfig";

export interface ProviderByokViewProps {
  view: ProviderConfigView;
  providers: ProviderDraftEntry[];
  selectedProvider: string | null;
  loading: boolean;
  saving: boolean;
  dirty: boolean;
  saved: boolean;
  error: string | null;
  errorCode: string | null;
  errorStatus: number | null;
  onChangeProvider: (index: number, patch: Partial<ProviderDraftEntry>) => void;
  onAddProvider: () => void;
  onRemoveProvider: (index: number) => void;
  onSelectProvider: (name: string | null) => void;
  onSave: () => void;
  onRefresh: () => void;
  onReset: () => void;
}

function stateTone(state: string): "ok" | "warn" | "bad" | "neutral" {
  if (state === "ok") return "ok";
  if (state === "missing") return "warn";
  if (state === "invalid" || state === "unavailable") return "bad";
  return "neutral";
}

export function ProviderByokView({
  view,
  providers,
  selectedProvider,
  loading,
  saving,
  dirty,
  saved,
  error,
  errorCode,
  errorStatus,
  onChangeProvider,
  onAddProvider,
  onRemoveProvider,
  onSelectProvider,
  onSave,
  onRefresh,
  onReset,
}: ProviderByokViewProps) {
  const { t } = useI18n();
  const mocked = view.simulated || view.state === "mock";
  const disabled = mocked || saving;
  const namedProviders = providers
    .map((entry) => entry.name.trim())
    .filter((name) => name.length > 0);
  const selectValue = selectedProvider && namedProviders.includes(selectedProvider) ? selectedProvider : "";
  const selectItems = [
    { value: "", label: t("byok.noDefault") },
    ...namedProviders.map((name) => ({ value: name, label: name })),
  ];
  const validationError = error ?? view.error;
  return (
    <div className="gd-stack">
      {mocked ? <Notice tone="warn">{t("byok.mockNotice")}</Notice> : null}
      <Row
        label="config.json"
        hint={view.path || "config path unavailable (HOME not resolved)"}
      >
        <StatusPill tone={stateTone(view.state)}>{view.state}</StatusPill>
        {mocked ? (
          <StatusPill tone="warn">{t("voice.webPreviewMock")}</StatusPill>
        ) : view.state === "ok" ? (
          <StatusPill tone="info">{t("byok.validated")}</StatusPill>
        ) : null}
      </Row>
      <div className="gd-hint">{view.note || PROVIDER_CONFIG_NOTE}</div>

      {validationError ? (
        <Notice tone="bad">
          {errorCode ? <span className="gd-mono">{errorCode}: </span> : null}
          {validationError}
          {errorStatus ? <span className="gd-hint"> (status {errorStatus})</span> : null}
        </Notice>
      ) : null}
      {view.state === "invalid" && view.error && !error ? (
        <Notice tone="bad">{t("byok.invalid", { error: view.error })}</Notice>
      ) : null}
      {saved && !validationError && view.state === "ok" && !mocked ? (
        <Notice tone="ok">{t("byok.savedNotice")}</Notice>
      ) : null}

      {providers.length === 0 ? (
        <EmptyState>{t("byok.empty")}</EmptyState>
      ) : (
        <div className="gd-provider-list">
          {providers.map((entry, index) => {
            const presence = keyPresenceForDraft(view, entry);
            return (
              <div className="gd-provider-row" key={index} data-testid={`provider-row-${index}`}>
                <div className="gd-provider-grid">
                  <label className="gd-field-label">
                    {t("byok.name", { index: index + 1 })}
                    <input
                      className="gd-input"
                      aria-label={t("byok.name", { index: index + 1 })}
                      value={entry.name}
                      disabled={disabled}
                      placeholder="openai"
                      onChange={(event) => onChangeProvider(index, { name: event.target.value })}
                    />
                  </label>
                  <label className="gd-field-label">
                    {t("byok.baseUrl")}
                    <input
                      className="gd-input"
                      aria-label={`${t("byok.name", { index: index + 1 })} · ${t("byok.baseUrl")}`}
                      value={entry.baseUrl}
                      disabled={disabled}
                      placeholder="https://api.example.test/v1"
                      onChange={(event) => onChangeProvider(index, { baseUrl: event.target.value })}
                    />
                  </label>
                  <label className="gd-field-label">
                    {t("byok.model")}
                    <input
                      className="gd-input"
                      aria-label={`${t("byok.name", { index: index + 1 })} · ${t("byok.model")}`}
                      value={entry.model}
                      disabled={disabled}
                      placeholder="model-name"
                      onChange={(event) => onChangeProvider(index, { model: event.target.value })}
                    />
                  </label>
                  <label className="gd-field-label">
                    {t("byok.apiKeyEnv")}
                    <input
                      className="gd-input"
                      aria-label={`${t("byok.name", { index: index + 1 })} · ${t("byok.apiKeyEnv")}`}
                      value={entry.apiKeyEnv}
                      disabled={disabled}
                      placeholder="OPENAI_API_KEY"
                      onChange={(event) => onChangeProvider(index, { apiKeyEnv: event.target.value })}
                    />
                  </label>
                </div>
                <div className="gd-provider-meta">
                  {presence === "present" ? (
                    <StatusPill tone="ok">{t("byok.envPresent")}</StatusPill>
                  ) : presence === "missing" ? (
                    <StatusPill tone="warn">{t("byok.envMissing")}</StatusPill>
                  ) : (
                    <StatusPill tone="neutral">{t("byok.envChecked")}</StatusPill>
                  )}
                  <Button
                    size="sm"
                    variant="glass"
                    disabled={disabled}
                    onClick={() => onRemoveProvider(index)}
                  >
                    {t("byok.remove")}
                  </Button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <Row
        label={t("byok.defaultProvider")}
        hint="Chosen provider/model state is saved to config.json; the model planner reads it on the next task. gd-config validates the provider exists."
      >
        <Select
          aria-label={t("byok.defaultProvider")}
          value={selectValue}
          disabled={disabled}
          onValueChange={(value) => onSelectProvider(value === "" ? null : value)}
          items={selectItems}
        />
      </Row>
      <div className="gd-hint">
        {t("byok.secretsHint")}{" "}
        <span className="gd-mono">goldendive doctor</span>.
      </div>

      <div className="gd-row" style={{ justifyContent: "flex-end", gap: 8 }}>
        <Button size="sm" variant="glass" disabled={disabled} onClick={onAddProvider}>
          {t("byok.add")}
        </Button>
        <Button size="sm" variant="glass" icon={<RefreshIcon />} disabled={saving} onClick={onRefresh}>
          {t("byok.reload")}
        </Button>
        <Button size="sm" variant="glass" disabled={disabled || !dirty} onClick={onReset}>
          {t("byok.reset")}
        </Button>
        <Button
          size="sm"
          variant="filled"
          disabled={disabled || loading}
          loading={saving}
          onClick={onSave}
        >
          {t("byok.save")}
        </Button>
      </div>
    </div>
  );
}

export function ProviderByokPanel() {
  const snapshot = useProviderConfig();
  const initial = providerConfigToDraft(snapshot.view);
  const [providers, setProviders] = useState<ProviderDraftEntry[]>(initial.providers);
  const [selectedProvider, setSelectedProvider] = useState<string | null>(initial.provider);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    const next = providerConfigToDraft(snapshot.view);
    setProviders(next.providers);
    setSelectedProvider(next.provider);
  }, [snapshot.view]);

  const changeProvider = (index: number, patch: Partial<ProviderDraftEntry>) => {
    setSaved(false);
    setProviders((prev) => prev.map((entry, idx) => (idx === index ? { ...entry, ...patch } : entry)));
  };
  const addProvider = () => {
    setSaved(false);
    setProviders((prev) => [...prev, emptyProviderDraft()]);
  };
  const removeProvider = (index: number) => {
    setSaved(false);
    const removed = providers[index]?.name.trim();
    setProviders((prev) => prev.filter((_, idx) => idx !== index));
    if (removed && selectedProvider === removed) {
      setSelectedProvider(null);
    }
  };
  const selectProvider = (name: string | null) => {
    setSaved(false);
    setSelectedProvider(name);
  };
  const reset = () => {
    setSaved(false);
    const next = providerConfigToDraft(snapshot.view);
    setProviders(next.providers);
    setSelectedProvider(next.provider);
  };
  const save = () => {
    setSaved(false);
    const input = draftToProviderConfigInput(providers, selectedProvider);
    void snapshot.save(input).then((ok) => {
      if (ok) setSaved(true);
    });
  };
  const refresh = () => {
    setSaved(false);
    void snapshot.refresh();
  };

  return (
    <ProviderByokView
      view={snapshot.view}
      providers={providers}
      selectedProvider={selectedProvider}
      loading={snapshot.loading}
      saving={snapshot.saving}
      dirty={!providerDraftEquals(providers, selectedProvider, snapshot.view)}
      saved={saved}
      error={snapshot.error}
      errorCode={snapshot.errorCode}
      errorStatus={snapshot.errorStatus}
      onChangeProvider={changeProvider}
      onAddProvider={addProvider}
      onRemoveProvider={removeProvider}
      onSelectProvider={selectProvider}
      onSave={save}
      onRefresh={refresh}
      onReset={reset}
    />
  );
}
