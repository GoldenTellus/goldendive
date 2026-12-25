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

const PERSISTENT_ITEMS = [
  { value: "none", label: "None" },
  { value: "signIn", label: "Sign-in" },
  { value: "allow", label: "Allow prompt" },
  { value: "transcript", label: "Transcript" },
  { value: "key", label: "Key capture" },
  { value: "queued", label: "Queued" },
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
      title="Output card"
      subtitle={`Default ${OUTPUT_CARD_DEFAULT_SECONDS}s (${OUTPUT_CARD_MIN_SECONDS}–${OUTPUT_CARD_MAX_SECONDS}s) · hover pauses & leave resets full · held / pinned / persistent never fade`}
      badge={
        <StatusPill tone={!card.visible ? "neutral" : card.hovered || card.held || card.pinned ? "warn" : "info"}>
          {!card.visible ? "faded out" : card.hovered ? "hover paused" : card.held ? "held" : card.pinned ? "pinned" : "counting"}
        </StatusPill>
      }
      testId="output-card"
    >
      <DemoBanner>
        Web preview demo only: local output-card timer. Real session results appear here when Tauri session data is
        present; the Output card panel window remains a minimal WebView window.
      </DemoBanner>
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
            <div className="gd-task-title">Result card preview</div>
            <div className="gd-task-meta">
              {card.visible ? `fades in ${outputCardSeconds(card)}s` : "faded out after timeout"} · remaining {card.remainingMs}ms
            </div>
          </div>
          <StatusPill tone={!card.visible ? "neutral" : "info"}>{card.visible ? "visible" : "hidden"}</StatusPill>
        </div>
        <div style={{ marginTop: 9 }}>
          <Progress value={card.totalMs - card.remainingMs} max={card.totalMs} aria-label="Output card remaining duration" />
        </div>
        <div className="gd-hint" style={{ marginTop: 6 }}>
          Hover this preview to pause; moving out resets the countdown from the full duration.
        </div>
      </div>

      <div className="gd-toolbar-row" style={{ marginTop: 12 }}>
        <Button size="sm" variant="glass" onClick={() => advance(1000)}>
          Tick 1s
        </Button>
        <Button size="sm" variant="glass" onClick={() => advance(5000)}>
          Tick 5s
        </Button>
        <Button size="sm" variant="filled" onClick={() => setCard(resetOutputCard(card))}>
          Reset
        </Button>
      </div>

      <Row label="Duration" hint="Clamped to 2–60s; default 20s.">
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
      <Row label="Hover (simulated)" hint="Same state transition as pointer enter/leave; leave resets from full.">
        <Switch
          aria-label="Output card hovered"
          checked={card.hovered}
          onCheckedChange={(checked) => setCard((prev) => setOutputHover(prev, checked))}
        />
      </Row>
      <Row label="Held" hint="Held cards stay visible and resume the remaining countdown when released.">
        <Switch
          aria-label="Output card held"
          checked={card.held}
          onCheckedChange={(checked) => setCard((prev) => setOutputHeld(prev, checked))}
        />
      </Row>
      <Row label="Pinned" hint="Pinned cards stay visible until unpinned.">
        <Switch
          aria-label="Output card pinned"
          checked={card.pinned}
          onCheckedChange={(checked) => setCard((prev) => setOutputPinned(prev, checked))}
        />
      </Row>
      <Row label="Persistent action" hint="Sign-in / allow / transcript / key / queued cards never auto-fade.">
        <Select
          aria-label="Output card persistent reason"
          value={persistent}
          onValueChange={(value) =>
            setCard((prev) => setOutputPersistent(prev, value === "none" ? null : (value as OutputPersistentReason)))
          }
          items={PERSISTENT_ITEMS}
        />
      </Row>
      {!card.visible ? (
        <Notice tone="warn">Card faded out at timeout. Reset restores it; persistent reasons would prevent fading.</Notice>
      ) : null}
    </Card>
  );
}
