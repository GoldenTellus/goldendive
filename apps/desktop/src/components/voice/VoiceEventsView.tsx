import {
  VOICE_EVENT_LIMIT,
  latestVoiceErrors,
  latestVoiceTranscripts,
  voiceEventLabel,
  voiceEventSummary,
  type VoiceEventView,
} from "../../lib/voiceRuntime";
import { EmptyState, StatusPill } from "../ui";
import { useI18n } from "../../hooks/useI18n";

function transcriptTone(kind: string): "ok" | "info" | "neutral" {
  if (kind === "transcript_final") return "ok";
  if (kind === "transcript_partial" || kind === "assistant_transcript") return "info";
  return "neutral";
}

export function VoiceEventsView({ events }: { events: VoiceEventView[] }) {
  const { t } = useI18n();
  const transcripts = latestVoiceTranscripts(events);
  const errors = latestVoiceErrors(events);
  return (
    <div className="gd-stack" style={{ gap: 10 }}>
      <div data-testid="voice-transcripts" aria-live="polite" aria-label="Latest voice transcripts">
        <div className="gd-task-row-top">
          <div className="gd-field-label">{t("voice.latestTranscripts")}</div>
          <StatusPill tone="neutral">{t("voice.shown", { count: transcripts.length })}</StatusPill>
        </div>
        {transcripts.length === 0 ? (
          <div className="gd-hint" style={{ marginTop: 6 }}>
            {t("voice.noTranscripts")}
          </div>
        ) : (
          <ul className="gd-list" style={{ marginTop: 6 }}>
            {transcripts.map((event, index) => (
              <li
                key={`${event.kind}-${event.utteranceId ?? "none"}-${event.atMs ?? index}-${index}`}
                className="gd-list-item"
                data-testid="voice-transcript-item"
                data-kind={event.kind}
              >
                <StatusPill tone={transcriptTone(event.kind)}>{voiceEventLabel(event.kind)}</StatusPill>{" "}
                <span>{event.text ?? t("voice.empty")}</span>
                {event.source ? <span className="gd-hint"> · source {event.source}</span> : null}
                {event.utteranceId != null ? (
                  <span className="gd-hint"> · utterance {event.utteranceId}</span>
                ) : null}
                {event.isFinal != null ? (
                  <span className="gd-hint"> · {event.isFinal ? "final" : "partial"}</span>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </div>

      {errors.length > 0 ? (
        <div data-testid="voice-event-errors" role="alert" aria-live="assertive">
          <div className="gd-field-label">{t("voice.eventErrors")}</div>
          <ul className="gd-list" style={{ marginTop: 6 }}>
            {errors.map((event, index) => (
              <li
                key={`error-${event.kind}-${index}`}
                className="gd-list-item"
                data-kind={event.kind}
              >
                <StatusPill tone="bad">{voiceEventLabel(event.kind)}</StatusPill>{" "}
                {event.errorCode ? <span className="gd-mono">{event.errorCode}</span> : null}
                {event.errorMessage ? <span> · {event.errorMessage}</span> : null}
                {event.reason ? <span className="gd-hint"> · reason {event.reason}</span> : null}
                {event.stage ? <span className="gd-hint"> · stage {event.stage}</span> : null}
              </li>
            ))}
          </ul>
        </div>
      ) : null}

      <div data-testid="voice-event-log">
        <div className="gd-task-row-top">
          <div className="gd-field-label">{t("voice.recentEvents")}</div>
          <StatusPill tone="neutral">
            {t("voice.bounded", { count: events.length, limit: VOICE_EVENT_LIMIT })}
          </StatusPill>
        </div>
        {events.length === 0 ? (
          <EmptyState>{t("voice.noEvents")}</EmptyState>
        ) : (
          <ul className="gd-list" style={{ marginTop: 6 }}>
            {events
              .slice()
              .reverse()
              .map((event, index) => {
                const summary = voiceEventSummary(event);
                return (
                  <li
                    key={`${events.length - index}-${event.kind}`}
                    className="gd-list-item"
                    data-testid="voice-event-item"
                    data-kind={event.kind}
                  >
                    <span className="gd-mono">{voiceEventLabel(event.kind)}</span>{" "}
                    <StatusPill tone={event.state === "failed" ? "bad" : "neutral"}>{event.state}</StatusPill>
                    {summary ? <span> · {summary}</span> : null}
                  </li>
                );
              })}
          </ul>
        )}
      </div>
    </div>
  );
}
