import { useState } from "react";
import { Button, Progress, Select, Slider, Switch } from "glisse";
import { Card, DemoBanner, Notice, Row, StatusPill } from "../ui";
import {
  OUTPUT_CARD_DEFAULT_SECONDS,
  OUTPUT_CARD_MAX_SECONDS,
  OUTPUT_CARD_MIN_SECONDS,
  createOutputCard,
  outputCardSeconds,
  resetOutputCard,
  setOutputHeld,
  setOutputHover,
  setOutputPersistent,
  setOutputPinned,
  tickOutputCard,
  type OutputCardState,
  type OutputPersistentReason,
} from "../../lib/outputCard";
import { updateSettings } from "../../lib/settings";
import type { DesktopSettings } from "../../lib/settings";
import type { SessionPanelState } from "../../lib/session";
import { OutputCardLive } from "./OutputCardLive";
import { useI18n } from "../../hooks/useI18n";
import type { MessageKey } from "../../lib/i18n";

const PERSISTENT_ITEM_KEYS: Array<{ value: OutputPersistentReason | "none"; labelKey: MessageKey }> = [
  { value: "none", labelKey: "output.none" },
  { value: "signIn", labelKey: "output.signIn" },
  { value: "allow", labelKey: "output.allow" },
  { value: "transcript", labelKey: "output.transcript" },
  { value: "key", labelKey: "output.key" },
  { value: "queued", labelKey: "output.queued" },
];

function initialCard(settings: DesktopSettings): OutputCardState {
  return createOutputCard({ seconds: settings.outputSeconds });
}

export function OutputCardPanel({
  settings,
  onChange,
  session,
}: {
  settings: DesktopSettings;
  onChange: (next: DesktopSettings) => void;
  session?: SessionPanelState;
}) {
  if (session?.source === "tauri") {
    return <OutputCardLive settings={settings} session={session} />;
  }
  return <OutputCardDemo settings={settings} onChange={onChange} />;
}

function OutputCardDemo({ settings, onChange }: { settings: DesktopSettings; onChange: (next: DesktopSettings) => void }) {
  const { t } = useI18n();
  const [card, setCard] = useState<OutputCardState>(() => initialCard(settings));

  function resize(seconds: number) {
    const next = createOutputCard({
      seconds,
      held: card.held,
      pinned: card.pinned,
      persistent: card.persistent,
    });
    setCard(next);
    onChange(updateSettings(settings, { outputSeconds: seconds }));
  }

  function advance(ms: number) {
    setCard((prev) => tickOutputCard(prev, ms));
  }

  const persistent = card.persistent ?? "none";

  return (
    <Card
      title={t("output.title")}
      subtitle={t("output.demoSubtitle", {
        default: OUTPUT_CARD_DEFAULT_SECONDS,
        min: OUTPUT_CARD_MIN_SECONDS,
        max: OUTPUT_CARD_MAX_SECONDS,
      })}
      badge={
        <StatusPill tone={!card.visible ? "neutral" : card.hovered || card.held || card.pinned ? "warn" : "info"}>
          {!card.visible
            ? t("output.badge.faded")
            : card.hovered
              ? t("output.badge.hover")
              : card.held
                ? t("output.badge.held")
                : card.pinned
                  ? t("output.badge.pinned")
                  : t("output.badge.counting")}
        </StatusPill>
      }
      testId="output-card"
    >
      <DemoBanner>{t("output.demoBanner")}</DemoBanner>
      <div
        className="gd-output-preview"
        style={{ marginTop: 12 }}
        data-faded={!card.visible}
        data-testid="output-preview"
        onMouseEnter={() => setCard((prev) => setOutputHover(prev, true))}
        onMouseLeave={() => setCard((prev) => setOutputHover(prev, false))}
      >
        <div className="gd-task-row-top">
          <div>
            <div className="gd-task-title">{t("output.previewTitle")}</div>
            <div className="gd-task-meta">
              {card.visible
                ? t("output.fadesIn", { seconds: outputCardSeconds(card) })
                : t("output.fadedTimeout")}{" "}
              · {t("output.remaining", { ms: card.remainingMs })}
            </div>
          </div>
          <StatusPill tone={!card.visible ? "neutral" : "info"}>
            {card.visible ? t("common.visible") : t("common.hidden")}
          </StatusPill>
        </div>
        <div style={{ marginTop: 9 }}>
          <Progress value={card.totalMs - card.remainingMs} max={card.totalMs} aria-label={t("output.progressAria")} />
        </div>
        <div className="gd-hint" style={{ marginTop: 6 }}>
          {t("output.previewHint")}
        </div>
      </div>

      <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
        <Button size="sm" variant="glass" onClick={() => advance(1000)}>
          {t("output.tick1")}
        </Button>
        <Button size="sm" variant="glass" onClick={() => advance(5000)}>
          {t("output.tick5")}
        </Button>
        <Button size="sm" variant="filled" onClick={() => setCard(resetOutputCard(card))}>
          {t("output.reset")}
        </Button>
      </div>

      <Row label={t("output.duration")} hint="Clamped to 2–60s; default 20s.">
        <span className="gd-mono">{outputCardSeconds(card) || 0}s</span>
        <Slider
          aria-label="Output card seconds"
          value={Math.round(card.totalMs / 1000)}
          min={OUTPUT_CARD_MIN_SECONDS}
          max={OUTPUT_CARD_MAX_SECONDS}
          step={1}
          onValueChange={resize}
          style={{ width: 140 }}
        />
      </Row>
      <Row label={t("output.hover")} hint="Same state transition as pointer enter/leave; leave resets from full.">
        <Switch
          aria-label="Output card hovered"
          checked={card.hovered}
          onCheckedChange={(checked) => setCard((prev) => setOutputHover(prev, checked))}
        />
      </Row>
      <Row label={t("output.held")} hint="Held cards stay visible and resume the remaining countdown when released.">
        <Switch
          aria-label="Output card held"
          checked={card.held}
          onCheckedChange={(checked) => setCard((prev) => setOutputHeld(prev, checked))}
        />
      </Row>
      <Row label={t("output.pinned")} hint="Pinned cards stay visible until unpinned.">
        <Switch
          aria-label="Output card pinned"
          checked={card.pinned}
          onCheckedChange={(checked) => setCard((prev) => setOutputPinned(prev, checked))}
        />
      </Row>
      <Row label={t("output.persistent")} hint="Sign-in / allow / transcript / key / queued cards never auto-fade.">
        <Select
          aria-label="Output card persistent reason"
          value={persistent}
          onValueChange={(value) =>
            setCard((prev) => setOutputPersistent(prev, value === "none" ? null : (value as OutputPersistentReason)))
          }
          items={PERSISTENT_ITEM_KEYS.map((item) => ({ value: item.value as string, label: t(item.labelKey) }))}
        />
      </Row>
      {!card.visible ? <Notice tone="warn">{t("output.fadedNotice")}</Notice> : null}
    </Card>
  );
}
