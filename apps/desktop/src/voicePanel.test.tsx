import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { VoiceRuntimeView } from "./components/voice/VoiceRuntimeView";
import { VoiceRuntimePanel } from "./components/voice/VoiceRuntimePanel";
import {
  MOCK_VOICE_DETAIL,
  VOICE_DISPATCH_MODES,
  VOICE_LIMITATIONS,
  createMockVoiceStatus,
  createVoicePttHold,
  submitVoiceSpeak,
  voiceControlAvailability,
  voiceDispatchAvailability,
  voiceEventSummary,
} from "./lib/voiceRuntime";
import { providerView, runningVoiceStatus, voiceEvent, voiceState, voiceStatus, voiceTurn } from "./test/voiceFixtures";
import { task as sessionTask } from "./test/sessionFixtures";

function noop() {}

function renderView(
  state: Parameters<typeof VoiceRuntimeView>[0]["state"],
  provider: Parameters<typeof VoiceRuntimeView>[0]["provider"] = providerView(),
): string {
  return renderToStaticMarkup(
    <VoiceRuntimeView
      state={state}
      provider={provider}
      onStart={noop}
      onStop={noop}
      onCancel={noop}
      onPtt={noop}
      onSpeak={noop}
      onRefresh={noop}
      onClearEvents={noop}
      onDismissError={noop}
    />,
  );
}

function decode(html: string): string {
  return html
    .replace(/&quot;/g, '"')
    .replace(/&#x27;/g, "'")
    .replace(/&amp;/g, "&");
}

function tag(html: string, testId: string): string {
  const match = html.match(new RegExp(`<[^>]*data-testid="${testId}"[^>]*>`));
  if (!match) throw new Error(`missing ${testId}`);
  return match[0];
}

describe("Voice runtime panel (SSR)", () => {
  it("renders live status, helper/STT readiness, transcripts, errors and bounded event log", () => {
    const events = [
      voiceEvent({ kind: "transcript_partial", text: "hey", utteranceId: 1, source: "cloud" }),
      voiceEvent({
        kind: "transcript_final",
        text: "open Safari",
        utteranceId: 1,
        source: "cloud",
        audioMs: 1200,
        truncated: false,
      }),
      voiceEvent({ kind: "assistant_transcript", text: "Opening Safari", isFinal: true }),
      voiceEvent({
        kind: "tts_audio_ended",
        audioEndId: "a1",
        reason: "finished",
        speechFallback: true,
      }),
      voiceEvent({
        kind: "tts_error",
        state: "degraded",
        errorCode: "tts_backend",
        errorMessage: "helper tts failed",
      }),
    ];
    const html = renderView(
      voiceState({
        status: runningVoiceStatus({ mode: "continuous", pendingTurns: 2 }),
        events,
      }),
    );

    expect(html).toContain("Voice runtime");
    expect(html).toContain("Tauri live voice service");
    expect(html).toContain("running");
    expect(html).toContain("active · engine ready");
    expect(html).toContain("mode continuous");
    expect(html).toContain("pending turns 2");
    expect(html).toContain("available");
    expect(html).toContain("openai · gpt-4o-mini-transcribe · key present · env OPENAI_API_KEY");
    expect(html).toContain("Helper AVSpeech");
    expect(html).toContain("voice-transcript-item");
    expect(html).toContain("open Safari");
    expect(html).toContain("Opening Safari");
    expect(html).toContain("tts_backend");
    expect(html).toContain("helper tts failed");
    expect(html).toContain('role="alert"');
    expect(html).toContain("Recent voice events");
    expect(html).toContain("5/64");
    expect(html).toContain("transcript final");
    expect(html).toContain("audioEnd=a1");
    expect(html).toContain("speech_fallback");
    expect(html).toContain("reason=finished");
    for (const limitation of VOICE_LIMITATIONS) expect(decode(html)).toContain(limitation);
    expect(html).toContain("Cloud STT only");
    expect(html).toContain("Wake-word gating is not available");
    expect(html).toContain("PCM audio");

    const start = tag(html, "voice-start");
    const stop = tag(html, "voice-stop");
    const cancel = tag(html, "voice-cancel");
    const ptt = tag(html, "voice-ptt");
    expect(start).toContain("disabled");
    expect(stop).not.toContain("disabled");
    expect(cancel).not.toContain("disabled");
    expect(ptt).toContain("disabled");
    expect(ptt).toContain('aria-pressed="false"');
    expect(html).toContain('aria-label="Push-to-talk (hold to talk)"');
    expect(html).toContain("0/2000");
    expect(tag(html, "voice-speak-input")).toMatch(/maxLength="2000"/i);
    expect(tag(html, "voice-speak-button")).toContain("disabled");
  });

  it("enables PTT only in ptt mode and reflects pressed/release state", () => {
    const runningPtt = voiceState({ status: runningVoiceStatus({ mode: "ptt" }) });
    const idleHtml = renderView(runningPtt);
    const ptt = tag(idleHtml, "voice-ptt");
    expect(ptt).not.toContain("disabled");
    expect(ptt).toContain('aria-pressed="false"');
    expect(idleHtml).toContain("Hold to talk");

    const pressedHtml = renderView({ ...runningPtt, pttPressed: true });
    expect(tag(pressedHtml, "voice-ptt")).toContain('aria-pressed="true"');
    expect(pressedHtml).toContain("Release to talk");
  });

  it("renders structured 400/409/503 errors with hints and no success claim", () => {
    const scenarios = [
      {
        status: 503,
        code: "provider_not_configured",
        message: "no STT provider is configured",
        hint: "Add an STT provider",
      },
      {
        status: 503,
        code: "stt_key_missing",
        message: "OPENAI_API_KEY is not set",
        hint: "Export the configured api_key_env variable",
      },
      {
        status: 503,
        code: "helper_unavailable",
        message: "helper socket not found",
        hint: "Start the helper from Settings",
      },
      {
        status: 409,
        code: "voice_not_started",
        message: "voice session is not started",
        hint: "Start a voice session before speaking",
      },
      {
        status: 400,
        code: "invalid_args",
        message: "mode must be 'continuous' or 'ptt'",
        hint: "Check mode (continuous or ptt)",
      },
    ];
    for (const scenario of scenarios) {
      const html = renderView(
        voiceState({
          error: `voice_start failed: ${scenario.message}`,
          errorCode: scenario.code,
          errorStatus: scenario.status,
        }),
      );
      expect(html).toContain(`Voice error (${scenario.status}) ${scenario.code}`);
      expect(decode(html)).toContain(scenario.message);
      expect(html).toContain(scenario.hint);
      expect(html).toContain("Dismiss error");
      expect(html).toContain("voice-error");
    }
  });

  it("renders the web preview mock as disabled with explicit limitations", () => {
    const html = renderView(
      voiceState({ source: "mock", status: createMockVoiceStatus() }),
      { ...providerView(), state: "mock", providers: [], selectedProvider: null },
    );
    expect(html).toContain(MOCK_VOICE_DETAIL);
    expect(html).toContain("Controls are disabled; voice never auto-starts.");
    expect(html).toContain("mock (no live voice)");
    expect(html).toContain("web preview mock");
    for (const id of ["voice-start", "voice-stop", "voice-cancel", "voice-ptt", "voice-speak-button"]) {
      expect(tag(html, id)).toContain("disabled");
    }
    expect(html).toContain("voice-limitations");
  });

  it("shows helper-unavailable and provider-key-missing readiness with disabled actions", () => {
    const html = renderView(
      voiceState({
        status: voiceStatus({ helperAvailable: false, helperCode: "unavailable", state: "idle" }),
        error: null,
      }),
      providerView({
        providers: [
          {
            name: "openai",
            baseUrl: "https://api.openai.com/v1",
            model: "gpt-4o-mini-transcribe",
            apiKeyEnv: "OPENAI_API_KEY",
            keyPresent: false,
          },
        ],
      }),
    );
    expect(html).toContain("Helper unavailable (unavailable)");
    expect(html).toContain("key missing");
    expect(html).toContain("env OPENAI_API_KEY");
    expect(tag(html, "voice-start")).toContain("disabled");
    expect(tag(html, "voice-ptt")).toContain("disabled");
    expect(tag(html, "voice-speak-button")).toContain("disabled");
    expect(html).toContain("Speak is enabled after voice_start creates the engine");
  });

  it("reports degradation and permission_denied without hiding controls", () => {
    const degraded = renderView(
      voiceState({ status: runningVoiceStatus({ state: "degraded", active: false }) }),
    );
    expect(degraded).toContain("Voice is degraded");
    const denied = renderView(
      voiceState({ status: voiceStatus({ state: "permission_denied", engineReady: true }) }),
    );
    expect(denied).toContain("Microphone permission denied");
    expect(denied).toContain("permission denied");
  });

  it("exposes a pure control matrix for availability", () => {
    const idle = voiceControlAvailability(voiceStatus(), "tauri", "idle");
    expect(idle).toMatchObject({ canStart: true, canStop: false, canCancel: false, canPtt: false, canSpeak: false });
    const running = voiceControlAvailability(runningVoiceStatus({ mode: "ptt" }), "tauri", "idle");
    expect(running).toMatchObject({ canStart: false, canStop: true, canCancel: true, canPtt: true, canSpeak: true });
    const busy = voiceControlAvailability(runningVoiceStatus({ mode: "ptt" }), "tauri", "stopping");
    expect(busy.canStop).toBe(false);
    expect(busy.canPtt).toBe(false);
    const mocked = voiceControlAvailability(runningVoiceStatus({ mode: "ptt" }), "mock", "idle");
    expect(mocked.preview).toBe(true);
    expect(mocked.canPtt).toBe(false);
    expect(mocked.canSpeak).toBe(false);

    expect(VOICE_DISPATCH_MODES).toEqual(["dry-run", "background"]);
    expect(voiceDispatchAvailability(runningVoiceStatus(), "tauri", "idle", 1)).toMatchObject({
      preview: false,
      running: true,
      canDispatch: true,
    });
    expect(voiceDispatchAvailability(runningVoiceStatus(), "tauri", "dispatching", 1).canDispatch).toBe(false);
    expect(voiceDispatchAvailability(runningVoiceStatus(), "tauri", "idle", 0).canDispatch).toBe(false);
    expect(voiceDispatchAvailability(voiceStatus(), "tauri", "idle", 1).canDispatch).toBe(false);
    expect(voiceDispatchAvailability(runningVoiceStatus(), "mock", "idle", 1).canDispatch).toBe(false);
  });

  it("renders collected turns with dry-run/background dispatch controls and honest disabled states", () => {
    const running = renderView(
      voiceState({
        status: runningVoiceStatus(),
        turns: [voiceTurn({ utteranceId: 7, text: "click 10 20" })],
      }),
    );
    expect(running).toContain("voice-turns");
    expect(running).toContain("voice-turn-item");
    expect(running).toContain("click 10 20");
    expect(running).toContain("turn 7");
    expect(running).toContain("Send last turn to session");
    expect(running).toContain("Send to session");
    expect(running).toContain("Dry-run (default, no OS input)");
    expect(running).toContain("Background (explicit helper dispatch)");
    expect(running).not.toContain("Drive (explicit consent + confirmation)");
    expect(running).toContain("Spoken text is untrusted input");
    expect(tag(running, "voice-dispatch-last")).not.toContain("disabled");
    expect(tag(running, "voice-dispatch-turn")).not.toContain("disabled");

    const empty = renderView(voiceState({ status: runningVoiceStatus() }));
    expect(empty).toContain("voice-turns-empty");
    expect(tag(empty, "voice-dispatch-last")).toContain("disabled");

    const idle = renderView(
      voiceState({ status: voiceStatus(), turns: [voiceTurn({ utteranceId: 8 })] }),
    );
    expect(idle).toContain("voice-dispatch-not-running");
    expect(tag(idle, "voice-dispatch-last")).toContain("disabled");
    expect(tag(idle, "voice-dispatch-turn")).toContain("disabled");

    const mocked = renderView(
      voiceState({
        source: "mock",
        status: createMockVoiceStatus(),
        turns: [voiceTurn({ utteranceId: 9 })],
      }),
    );
    expect(mocked).toContain("voice-dispatch-preview");
    expect(tag(mocked, "voice-dispatch-last")).toContain("disabled");
  });

  it("renders session dispatch task summaries and per-turn structured errors", () => {
    const html = renderView(
      voiceState({
        status: runningVoiceStatus(),
        lastDispatch: {
          mode: "background",
          turns: [
            {
              utteranceId: 1,
              source: "cloud",
              atMs: 1_000,
              task: sessionTask({
                taskId: "task-9",
                mode: "background",
                summary: "background · 1 step(s): click",
              }),
              error: null,
            },
            {
              utteranceId: 2,
              source: "cloud",
              atMs: 2_000,
              task: null,
              error: {
                status: 409,
                code: "run_in_progress",
                message: "another agent run is in progress",
              },
            },
          ],
        },
      }),
    );
    expect(html).toContain("voice-dispatch-results");
    expect(html).toContain("Session dispatch result (background)");
    expect(html).toContain("background · 1 step(s): click");
    expect(html).toContain("task-9");
    expect(html).toContain("run_in_progress");
    expect(html).toContain("another agent run is in progress");
    expect(html).toContain("status 409");
    expect(html).toContain("Another session task is active");
  });

  it("drives PTT press/release and speak submit interactions through callbacks", async () => {
    const pttCalls: boolean[] = [];
    const hold = createVoicePttHold();
    expect(hold.press(false, (pressed) => pttCalls.push(pressed))).toBe(false);
    expect(hold.press(true, (pressed) => pttCalls.push(pressed))).toBe(true);
    expect(hold.press(true, (pressed) => pttCalls.push(pressed))).toBe(false);
    await Promise.resolve();
    expect(hold.release((pressed) => pttCalls.push(pressed))).toBe(true);
    expect(hold.release((pressed) => pttCalls.push(pressed))).toBe(false);
    expect(pttCalls).toEqual([true, false]);

    const failed = createVoicePttHold();
    expect(failed.press(true, () => false)).toBe(true);
    await Promise.resolve();
    expect(failed.held).toBe(false);
    expect(failed.release(() => {})).toBe(false);

    const spoken: string[] = [];
    expect(submitVoiceSpeak("  hello  ", (text) => spoken.push(text))).toBeNull();
    expect(spoken).toEqual(["hello"]);
    expect(submitVoiceSpeak("   ", (text) => spoken.push(text))).toContain("must not be empty");
    expect(submitVoiceSpeak("x".repeat(2_001), (text) => spoken.push(text))).toContain("exceeds 2000");
    expect(spoken).toHaveLength(1);
  });

  it("summarizes event payload fields used by the event log", () => {
    const summary = voiceEventSummary(
      voiceEvent({
        kind: "transcript_final",
        text: "hello",
        source: "cloud",
        utteranceId: 7,
        audioMs: 800,
        truncated: true,
        audioEndId: null,
      }),
    );
    expect(summary).toContain("“hello”");
    expect(summary).toContain("source=cloud");
    expect(summary).toContain("utterance=7");
    expect(summary).toContain("800ms");
    expect(summary).toContain("truncated");
  });

  it("mounts the voice runtime inside Settings › Voice via the panel wrapper", () => {
    const html = renderToStaticMarkup(<VoiceRuntimePanel />);
    expect(html).toContain("Voice runtime");
    expect(html).toContain(MOCK_VOICE_DETAIL);
    expect(html).toContain("Web preview mock");
  });
});
