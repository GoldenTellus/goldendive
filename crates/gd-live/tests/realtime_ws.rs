use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use gd_agent::{PlanRequest, Planner, SessionConfig, StopReason};
use gd_core::FakeExecutor;
use gd_live::{
    base64_decode, base64_encode, dispatch_voice_turn, InterruptReason, LiveError, LiveStopReason,
    RealtimeCommand, RealtimeConfig, RealtimeEndpoint, RealtimeEvent, RealtimeProvider,
    RealtimeSession, RealtimeSessionConfig, RealtimeTiming, RealtimeTool, TranscriptSource,
    VecEventSink, VoiceAgentOutcome, VoiceBridge, VoiceBridgeConfig, VoiceBridgeEvent,
    VoiceTurnRouter,
};
use gd_model::{CancelToken, EgressPolicy, SecretString};
use gd_stt::{
    FakeStreamingAsr, FakeTts, GateConfig, GatingMode, InputGate, PipelineConfig, VoicePipeline,
};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, Notify};
use tokio_tungstenite::tungstenite::handshake::server::Request;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{accept_async, accept_hdr_async, WebSocketStream};

const SECRET: &str = "sk-goldendive-test-secret-123";
const WAIT: Duration = Duration::from_secs(2);

#[derive(Clone, Default)]
struct RecordingTiming {
    now: Arc<AtomicU64>,
    sleeps: Arc<Mutex<Vec<u64>>>,
    block: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl RecordingTiming {
    fn new() -> Self {
        Self::default()
    }

    fn blocked() -> Self {
        let timing = Self::new();
        timing.block.store(true, Ordering::SeqCst);
        timing
    }

    fn set_now(&self, ms: u64) {
        self.now.store(ms, Ordering::SeqCst);
    }

    fn release_one_sleep(&self) {
        self.notify.notify_one();
    }

    fn delays(&self) -> Vec<u64> {
        self.sleeps.lock().expect("lock").clone()
    }
}

impl RealtimeTiming for RecordingTiming {
    fn now_ms(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }

    fn sleep(&self, delay_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        let sleeps = self.sleeps.clone();
        let block = self.block.clone();
        let notify = self.notify.clone();
        Box::pin(async move {
            sleeps.lock().expect("lock").push(delay_ms);
            if block.load(Ordering::SeqCst) {
                notify.notified().await;
            }
        })
    }
}

struct Client {
    cmd_tx: mpsc::Sender<RealtimeCommand>,
    ev_rx: mpsc::Receiver<RealtimeEvent>,
    cancel: CancelToken,
    handle: tokio::task::JoinHandle<Result<(), LiveError>>,
}

fn spawn_session(cfg: RealtimeConfig, timing: RecordingTiming) -> Client {
    let (cmd_tx, mut cmd_rx) = mpsc::channel(64);
    let (ev_tx, ev_rx) = mpsc::channel(256);
    let cancel = CancelToken::new();
    let child_cancel = cancel.clone();
    let handle = tokio::spawn(async move {
        let session = RealtimeSession::new(cfg)?.with_timing(Box::new(timing));
        session.run(&mut cmd_rx, &ev_tx, &child_cancel).await
    });
    Client {
        cmd_tx,
        ev_rx,
        cancel,
        handle,
    }
}

impl Client {
    async fn send(&self, command: RealtimeCommand) {
        self.cmd_tx.send(command).await.expect("send command");
    }

    async fn next_event(&mut self, seen: &mut Vec<RealtimeEvent>) -> RealtimeEvent {
        let event = tokio::time::timeout(WAIT, self.ev_rx.recv())
            .await
            .expect("timed out waiting for realtime event")
            .expect("event channel closed");
        seen.push(event.clone());
        event
    }

    async fn wait_for<F>(
        &mut self,
        seen: &mut Vec<RealtimeEvent>,
        mut predicate: F,
    ) -> RealtimeEvent
    where
        F: FnMut(&RealtimeEvent) -> bool,
    {
        loop {
            let event = self.next_event(seen).await;
            if predicate(&event) {
                return event;
            }
        }
    }

    async fn finish(mut self, seen: &mut Vec<RealtimeEvent>) -> Result<(), LiveError> {
        let result = tokio::time::timeout(WAIT, self.handle)
            .await
            .expect("session task timed out")
            .expect("session task panicked");
        while let Ok(event) = self.ev_rx.try_recv() {
            seen.push(event);
        }
        result
    }
}

fn test_config(provider: RealtimeProvider, url: String) -> RealtimeConfig {
    let endpoint = RealtimeEndpoint::custom(provider, url, provider.default_model());
    let session = RealtimeSessionConfig::new(provider.default_model())
        .with_voice("alloy")
        .with_instructions("be brief")
        .with_tools([RealtimeTool::new("click", json!({"type": "object"}))
            .with_description("click a target")]);
    RealtimeConfig::new(endpoint, SecretString::new(SECRET))
        .with_session(session)
        .with_egress(EgressPolicy::for_local_tests())
        .with_connect_timeout_ms(2_000)
        .with_write_timeout_ms(2_000)
}

async fn send_json(ws: &mut WebSocketStream<TcpStream>, value: Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .expect("send server frame");
}

async fn recv_json(ws: &mut WebSocketStream<TcpStream>) -> Value {
    loop {
        match tokio::time::timeout(WAIT, ws.next())
            .await
            .expect("server read timed out")
            .expect("server stream ended")
        {
            Ok(Message::Text(text)) => {
                return serde_json::from_str(text.as_str()).expect("valid json frame");
            }
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => continue,
            Ok(Message::Close(frame)) => panic!("unexpected close frame: {frame:?}"),
            Ok(other) => panic!("unexpected server frame: {other:?}"),
            Err(err) => panic!("server websocket error: {err}"),
        }
    }
}

async fn recv_until_close(ws: &mut WebSocketStream<TcpStream>) -> Vec<Value> {
    let mut frames = Vec::new();
    loop {
        match tokio::time::timeout(WAIT, ws.next())
            .await
            .expect("server close wait timed out")
            .expect("server stream ended")
        {
            Ok(Message::Text(text)) => {
                frames.push(serde_json::from_str(text.as_str()).expect("valid json frame"));
            }
            Ok(Message::Close(_)) => return frames,
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => continue,
            Ok(other) => panic!("unexpected server frame while closing: {other:?}"),
            Err(_) => return frames,
        }
    }
}

#[tokio::test]
async fn openai_handshake_stream_barge_in_tool_errors_and_secret_redaction() {
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let headers_seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let server = {
        let listener = listener.clone();
        let headers_seen = headers_seen.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let headers_clone = headers_seen.clone();
            let ws = accept_hdr_async(
                stream,
                move |req: &Request, resp: tokio_tungstenite::tungstenite::handshake::server::Response| {
                    let mut out = headers_clone.lock().expect("lock");
                    for (name, value) in req.headers() {
                        out.push((
                            name.as_str().to_string(),
                            value.to_str().unwrap_or("").to_string(),
                        ));
                    }
                    Ok(resp)
                },
            )
            .await
            .unwrap();
            let mut ws = ws;
            send_json(
                &mut ws,
                json!({"type": "session.created", "session": {"id": "sess-1", "model": "gpt-realtime"}}),
            )
            .await;

            let update = recv_json(&mut ws).await;
            assert_eq!(update["type"], "session.update");
            assert_eq!(update["session"]["model"], "gpt-realtime");
            assert_eq!(update["session"]["voice"], "alloy");
            assert_eq!(update["session"]["instructions"], "be brief");
            assert_eq!(update["session"]["input_audio_format"], "pcm16");
            assert_eq!(update["session"]["output_audio_format"], "pcm16");
            assert_eq!(update["session"]["turn_detection"]["type"], "server_vad");
            assert_eq!(update["session"]["tools"][0]["name"], "click");
            send_json(
                &mut ws,
                json!({"type": "session.updated", "session": {"model": "gpt-realtime"}}),
            )
            .await;

            let append = recv_json(&mut ws).await;
            assert_eq!(append["type"], "input_audio_buffer.append");
            let sent_pcm = base64_decode(append["audio"].as_str().unwrap(), 1024).unwrap();
            assert_eq!(sent_pcm, vec![0u8, 1, 2, 3]);
            let commit = recv_json(&mut ws).await;
            assert_eq!(commit["type"], "input_audio_buffer.commit");

            send_json(
                &mut ws,
                json!({"type": "input_audio_buffer.speech_started"}),
            )
            .await;
            send_json(
                &mut ws,
                json!({"type": "conversation.item.input_audio_transcription.delta", "item_id": "u1", "delta": "hel"}),
            )
            .await;
            send_json(
                &mut ws,
                json!({"type": "conversation.item.input_audio_transcription.delta", "item_id": "u1", "delta": "lo"}),
            )
            .await;
            send_json(
                &mut ws,
                json!({"type": "conversation.item.input_audio_transcription.completed", "item_id": "u1", "transcript": "hello"}),
            )
            .await;
            send_json(
                &mut ws,
                json!({"type": "response.created", "response": {"id": "r1"}}),
            )
            .await;
            send_json(
                &mut ws,
                json!({"type": "response.audio_transcript.delta", "item_id": "a1", "delta": "hi"}),
            )
            .await;
            send_json(
                &mut ws,
                json!({"type": "response.audio_transcript.done", "item_id": "a1", "transcript": "hi there"}),
            )
            .await;
            let audio = vec![7u8; 960];
            send_json(
                &mut ws,
                json!({
                    "type": "response.audio.delta",
                    "response_id": "r1",
                    "item_id": "item-1",
                    "delta": base64_encode(&audio),
                }),
            )
            .await;

            // Server VAD speech onset while a response is playing => barge-in.
            send_json(
                &mut ws,
                json!({"type": "input_audio_buffer.speech_started"}),
            )
            .await;
            let cancel = recv_json(&mut ws).await;
            assert_eq!(cancel["type"], "response.cancel");
            let truncate = recv_json(&mut ws).await;
            assert_eq!(truncate["type"], "conversation.item.truncate");
            assert_eq!(truncate["item_id"], "item-1");
            assert_eq!(truncate["audio_end_ms"], 20);

            send_json(
                &mut ws,
                json!({
                    "type": "error",
                    "error": {"code": "upstream", "message": format!("failed with key {SECRET}")},
                }),
            )
            .await;
            send_json(
                &mut ws,
                json!({
                    "type": "response.output_item.added",
                    "item": {"type": "function_call", "call_id": "c1", "name": "click", "arguments": ""},
                }),
            )
            .await;
            send_json(
                &mut ws,
                json!({"type": "response.function_call_arguments.delta", "delta": "{\"x\":1}"}),
            )
            .await;
            send_json(
                &mut ws,
                json!({
                    "type": "response.output_item.done",
                    "item": {"type": "function_call", "call_id": "c1", "name": "click", "arguments": "{\"x\":1}"},
                }),
            )
            .await;

            let tool_item = recv_json(&mut ws).await;
            assert_eq!(tool_item["type"], "conversation.item.create");
            assert_eq!(tool_item["item"]["type"], "function_call_output");
            assert_eq!(tool_item["item"]["call_id"], "c1");
            assert_eq!(tool_item["item"]["output"], "ok");
            let followup = recv_json(&mut ws).await;
            assert_eq!(followup["type"], "response.create");

            send_json(
                &mut ws,
                json!({"type": "response.done", "response": {"id": "r1", "status": "completed"}}),
            )
            .await;

            let leftovers = recv_until_close(&mut ws).await;
            assert!(leftovers.is_empty(), "unexpected frames: {leftovers:?}");
        })
    };

    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        RecordingTiming::new(),
    );
    let mut seen = Vec::new();

    let created = client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::SessionCreated { .. })
        })
        .await;
    assert!(matches!(
        created,
        RealtimeEvent::SessionCreated { session_id: Some(ref id), .. } if id == "sess-1"
    ));
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::SessionUpdated { .. })
        })
        .await;
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::Phase {
            phase: gd_live::LivePhase::Streaming
        }
    )));

    client
        .send(RealtimeCommand::AppendAudio(vec![0, 1, 2, 3]))
        .await;
    client.send(RealtimeCommand::CommitAudio).await;

    let mut partials: Vec<String> = Vec::new();
    let mut final_user = None;
    let mut saw_assistant_final = false;
    let mut saw_audio = false;
    let mut saw_playing_phase = false;
    loop {
        let event = client.next_event(&mut seen).await;
        match &event {
            RealtimeEvent::UserTranscript { text, is_final } if !is_final => {
                partials.push(text.clone());
            }
            RealtimeEvent::UserTranscript { text, is_final } if *is_final => {
                final_user = Some(text.clone());
            }
            RealtimeEvent::AssistantTranscript { text, is_final } if *is_final => {
                assert_eq!(text, "hi there");
                saw_assistant_final = true;
            }
            RealtimeEvent::AudioDelta { bytes, .. } => {
                assert_eq!(bytes, &vec![7u8; 960]);
                saw_audio = true;
            }
            RealtimeEvent::Phase {
                phase: gd_live::LivePhase::Playing,
            } => saw_playing_phase = true,
            RealtimeEvent::Interrupted {
                reason: InterruptReason::BargeIn,
            } => break,
            _ => {}
        }
    }
    assert_eq!(partials, vec!["hel", "hello"]);
    assert_eq!(final_user.as_deref(), Some("hello"));
    assert!(saw_assistant_final && saw_audio && saw_playing_phase);

    let error = client
        .wait_for(&mut seen, |e| matches!(e, RealtimeEvent::Error { .. }))
        .await;
    if let RealtimeEvent::Error { code, message } = error {
        assert_eq!(code.as_deref(), Some("upstream"));
        assert!(!message.contains(SECRET), "secret leaked: {message}");
        assert!(
            message.contains("[REDACTED]"),
            "expected redaction: {message}"
        );
    }

    client
        .wait_for(&mut seen, |e| matches!(e, RealtimeEvent::ToolCall { .. }))
        .await;
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::ToolCallDelta { call_id, arguments_delta, .. }
            if call_id == "c1" && arguments_delta == "{\"x\":1}"
    )));
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::ToolCall { call_id, name, arguments }
            if call_id == "c1" && name == "click" && arguments == "{\"x\":1}"
    )));

    client
        .send(RealtimeCommand::ToolResult {
            call_id: "c1".into(),
            output: "ok".into(),
        })
        .await;
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::ResponseDone { .. })
        })
        .await;

    client.send(RealtimeCommand::Close).await;
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();

    let headers = headers_seen.lock().expect("lock").clone();
    assert!(headers
        .iter()
        .any(|(name, value)| name.eq_ignore_ascii_case("authorization")
            && value == &format!("Bearer {SECRET}")));
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::Stopped {
            reason: LiveStopReason::Closed
        }
    )));
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::Phase {
            phase: gd_live::LivePhase::Stopped
        }
    )));
    let debug = format!("{:?}", seen);
    assert!(
        !debug.contains(SECRET),
        "secret leaked into events: {debug}"
    );
}

#[tokio::test]
async fn reconnect_backoff_never_replays_audio_and_resets_after_stable() {
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let first_frames = Arc::new(Mutex::new(Vec::<Value>::new()));
    let server = {
        let listener = listener.clone();
        let first_frames = first_frames.clone();
        tokio::spawn(async move {
            // Connection 1: receives "old" audio, then drops abruptly.
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            first_frames.lock().expect("lock").push(first);
            send_json(
                &mut ws,
                json!({"type": "session.created", "session": {"id": "s1"}}),
            )
            .await;
            let append = recv_json(&mut ws).await;
            assert_eq!(append["type"], "input_audio_buffer.append");
            assert_eq!(
                base64_decode(append["audio"].as_str().unwrap(), 64).unwrap(),
                b"old!"
            );
            drop(ws);

            // Connection 2: must start with session.update, then only "new" audio.
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            first_frames.lock().expect("lock").push(first);
            send_json(
                &mut ws,
                json!({"type": "session.created", "session": {"id": "s2"}}),
            )
            .await;
            let append = recv_json(&mut ws).await;
            assert_eq!(append["type"], "input_audio_buffer.append");
            assert_eq!(
                base64_decode(append["audio"].as_str().unwrap(), 64).unwrap(),
                b"new!"
            );
            let commit = recv_json(&mut ws).await;
            assert_eq!(commit["type"], "input_audio_buffer.commit");
            drop(ws);

            // Connection 3: drop quickly after session update.
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            first_frames.lock().expect("lock").push(first);
            send_json(
                &mut ws,
                json!({"type": "session.created", "session": {"id": "s3"}}),
            )
            .await;
            drop(ws);

            // Connection 4: stays until client closes.
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            first_frames.lock().expect("lock").push(first);
            send_json(
                &mut ws,
                json!({"type": "session.created", "session": {"id": "s4"}}),
            )
            .await;
            let leftovers = recv_until_close(&mut ws).await;
            assert!(leftovers.is_empty(), "unexpected frames: {leftovers:?}");
        })
    };

    let timing = RecordingTiming::new();
    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        )
        .with_max_attempts(None),
        timing.clone(),
    );
    let mut seen = Vec::new();

    // Conn 1.
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::SessionCreated { .. })
        })
        .await;
    client
        .send(RealtimeCommand::AppendAudio(b"old!".to_vec()))
        .await;
    let reconnecting1 = client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnecting { .. })
        })
        .await;
    assert!(matches!(
        reconnecting1,
        RealtimeEvent::Reconnecting {
            attempt: 1,
            delay_ms: 1_000,
            revalidate: true,
            replay: false
        }
    ));

    // Conn 2.
    let reconnected1 = client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnected { .. })
        })
        .await;
    assert!(matches!(
        reconnected1,
        RealtimeEvent::Reconnected { attempt: 1 }
    ));
    client
        .send(RealtimeCommand::AppendAudio(b"new!".to_vec()))
        .await;
    client.send(RealtimeCommand::CommitAudio).await;
    let reconnecting2 = client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnecting { .. })
        })
        .await;
    assert!(matches!(
        reconnecting2,
        RealtimeEvent::Reconnecting {
            attempt: 2,
            delay_ms: 2_000,
            revalidate: true,
            replay: false
        }
    ));

    // Conn 3.
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnected { .. })
        })
        .await;
    let reconnecting3 = client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnecting { .. })
        })
        .await;
    assert!(matches!(
        reconnecting3,
        RealtimeEvent::Reconnecting {
            attempt: 3,
            delay_ms: 4_000,
            revalidate: true,
            replay: false
        }
    ));

    // Conn 4.
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnected { .. })
        })
        .await;
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::SessionCreated { .. })
        })
        .await;
    client.send(RealtimeCommand::Close).await;
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();

    assert_eq!(timing.delays(), vec![1_000, 2_000, 4_000]);
    assert!(seen
        .iter()
        .any(|e| matches!(e, RealtimeEvent::Reconnected { attempt: 3 })));
    let reconnects: Vec<u8> = seen
        .iter()
        .filter_map(|e| match e {
            RealtimeEvent::Reconnecting { attempt, .. } => Some(*attempt),
            _ => None,
        })
        .collect();
    assert_eq!(reconnects, vec![1, 2, 3]);
}

#[tokio::test]
async fn stable_30s_connection_resets_backoff_attempts() {
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            // Conn 1: short-lived.
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            drop(ws);

            // Conn 2: lasts >= 30 s in the injected clock before dropping.
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            let commit = recv_json(&mut ws).await;
            assert_eq!(commit["type"], "input_audio_buffer.commit");
            drop(ws);
        })
    };

    let timing = RecordingTiming::blocked();
    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        timing.clone(),
    );
    let mut seen = Vec::new();

    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::SessionCreated { .. })
        })
        .await;
    let first = client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnecting { .. })
        })
        .await;
    assert!(matches!(
        first,
        RealtimeEvent::Reconnecting {
            attempt: 1,
            delay_ms: 1_000,
            ..
        }
    ));
    // Commands issued during the reconnect sleep are dropped, never replayed.
    client
        .send(RealtimeCommand::AppendAudio(b"queued".to_vec()))
        .await;
    client
        .send(RealtimeCommand::ToolResult {
            call_id: "stale".into(),
            output: "old".into(),
        })
        .await;
    tokio::task::yield_now().await;
    timing.release_one_sleep();

    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnected { .. })
        })
        .await;
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::SessionCreated { .. })
        })
        .await;
    // The connection was stable for 30 s before dropping.
    timing.set_now(31_000);
    client.send(RealtimeCommand::CommitAudio).await;

    let second = client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnecting { .. })
        })
        .await;
    assert!(
        matches!(
            second,
            RealtimeEvent::Reconnecting {
                attempt: 1,
                delay_ms: 1_000,
                ..
            }
        ),
        "30s stable reset should restart backoff: {second:?}"
    );
    client.send(RealtimeCommand::Close).await;
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();
    assert_eq!(timing.delays(), vec![1_000, 1_000]);
}

#[tokio::test]
async fn auth_failures_do_not_retry() {
    // Handshake rejection with HTTP 401.
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 2048];
            let _ = tokio::time::timeout(Duration::from_millis(500), stream.read(&mut buf)).await;
            stream
                .write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await
                .unwrap();
            let _ = stream.shutdown().await;
        })
    };
    let client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        RecordingTiming::new(),
    );
    let mut seen = Vec::new();
    let err = client.finish(&mut seen).await.unwrap_err();
    assert!(
        matches!(err, LiveError::AuthFailed(_)),
        "expected auth failure, got {err:?}"
    );
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::Stopped {
            reason: LiveStopReason::AuthFailed
        }
    )));
    assert!(!seen
        .iter()
        .any(|e| matches!(e, RealtimeEvent::Reconnecting { .. })));
    server.await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err(),
        "auth failure must not reconnect"
    );

    // Server-side auth error event also stops without retry.
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(
                &mut ws,
                json!({"type": "error", "error": {"code": "invalid_api_key", "message": "bad credentials"}}),
            )
            .await;
            let _ = recv_until_close(&mut ws).await;
        })
    };
    let client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        RecordingTiming::new(),
    );
    let mut seen = Vec::new();
    let err = client.finish(&mut seen).await.unwrap_err();
    assert!(matches!(err, LiveError::AuthFailed(_)));
    server.await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err(),
        "auth error event must not reconnect"
    );
}

#[tokio::test]
async fn mute_cancels_playback_and_aborts_reconnect_sleep() {
    // Part A: mute while a response is playing sends cancel + truncate and stops retries.
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            send_json(
                &mut ws,
                json!({"type": "response.created", "response": {"id": "r1"}}),
            )
            .await;
            let audio = vec![3u8; 480];
            send_json(
                &mut ws,
                json!({
                    "type": "response.audio.delta",
                    "response_id": "r1",
                    "item_id": "item-9",
                    "delta": base64_encode(&audio),
                }),
            )
            .await;
            let cancel = recv_json(&mut ws).await;
            assert_eq!(cancel["type"], "response.cancel");
            let truncate = recv_json(&mut ws).await;
            assert_eq!(truncate["type"], "conversation.item.truncate");
            assert_eq!(truncate["item_id"], "item-9");
            assert_eq!(truncate["audio_end_ms"], 10);
            drop(ws);
        })
    };
    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        RecordingTiming::new(),
    );
    let mut seen = Vec::new();
    client
        .wait_for(&mut seen, |e| matches!(e, RealtimeEvent::AudioDelta { .. }))
        .await;
    client.send(RealtimeCommand::SetMuted(true)).await;
    client
        .wait_for(&mut seen, |e| {
            matches!(
                e,
                RealtimeEvent::Interrupted {
                    reason: InterruptReason::Muted
                }
            )
        })
        .await;
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::Stopped {
            reason: LiveStopReason::Muted
        }
    )));
    assert!(!seen
        .iter()
        .any(|e| matches!(e, RealtimeEvent::Reconnecting { .. })));
    assert!(
        tokio::time::timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );

    // Part B: mute during the reconnect backoff sleep aborts without reconnecting.
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            drop(ws);
        })
    };
    let timing = RecordingTiming::blocked();
    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        timing.clone(),
    );
    let mut seen = Vec::new();
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnecting { .. })
        })
        .await;
    client.send(RealtimeCommand::SetMuted(true)).await;
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();
    assert_eq!(timing.delays(), vec![1_000]);
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::Stopped {
            reason: LiveStopReason::Muted
        }
    )));
    assert!(
        tokio::time::timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn cancellation_stops_connected_and_backoff_states() {
    // Connected cancellation.
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            let _ = recv_until_close(&mut ws).await;
        })
    };
    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        RecordingTiming::new(),
    );
    let mut seen = Vec::new();
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::SessionCreated { .. })
        })
        .await;
    client.cancel.cancel();
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::Stopped {
            reason: LiveStopReason::Cancelled
        }
    )));

    // Cancellation during blocked backoff.
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            drop(ws);
        })
    };
    let timing = RecordingTiming::blocked();
    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        timing.clone(),
    );
    let mut seen = Vec::new();
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::Reconnecting { .. })
        })
        .await;
    client.cancel.cancel();
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();
    assert_eq!(timing.delays(), vec![1_000]);
    assert!(seen.iter().any(|e| matches!(
        e,
        RealtimeEvent::Stopped {
            reason: LiveStopReason::Cancelled
        }
    )));
}

#[tokio::test]
async fn explicit_cancel_command_sends_cancel_and_truncate() {
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            send_json(
                &mut ws,
                json!({"type": "response.created", "response": {"id": "r1"}}),
            )
            .await;
            send_json(
                &mut ws,
                json!({
                    "type": "response.audio.delta",
                    "response_id": "r1",
                    "item_id": "item-7",
                    "delta": base64_encode(&vec![5u8; 960]),
                }),
            )
            .await;
            let cancel = recv_json(&mut ws).await;
            assert_eq!(cancel["type"], "response.cancel");
            let truncate = recv_json(&mut ws).await;
            assert_eq!(truncate["type"], "conversation.item.truncate");
            assert_eq!(truncate["item_id"], "custom-item");
            assert_eq!(truncate["content_index"], 0);
            assert_eq!(truncate["audio_end_ms"], 55);
            let _ = recv_until_close(&mut ws).await;
        })
    };
    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        RecordingTiming::new(),
    );
    let mut seen = Vec::new();
    client
        .wait_for(&mut seen, |e| matches!(e, RealtimeEvent::AudioDelta { .. }))
        .await;
    client
        .send(RealtimeCommand::CancelResponse {
            item_id: Some("custom-item".into()),
            audio_end_ms: Some(55),
        })
        .await;
    client
        .wait_for(&mut seen, |e| {
            matches!(
                e,
                RealtimeEvent::Interrupted {
                    reason: InterruptReason::BargeIn
                }
            )
        })
        .await;
    client.send(RealtimeCommand::Close).await;
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();
}

#[tokio::test]
async fn bounds_egress_and_secret_config_validation() {
    // Oversized inbound frame stops with no retry.
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let _ = recv_json(&mut ws).await;
            send_json(
                &mut ws,
                json!({"type": "error", "error": {"message": "x".repeat(512)}}),
            )
            .await;
            let _ = recv_until_close(&mut ws).await;
        })
    };
    let client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        )
        .with_max_message_bytes(128),
        RecordingTiming::new(),
    );
    let mut seen = Vec::new();
    let err = client.finish(&mut seen).await.unwrap_err();
    assert!(
        matches!(err, LiveError::MessageTooLarge { max: 128, .. }),
        "expected size bound error, got {err:?}"
    );
    server.await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );

    // Utterance byte cap rejects overflow locally without sending it.
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            let second = recv_json(&mut ws).await;
            assert_eq!(second["type"], "input_audio_buffer.append");
            assert_eq!(
                base64_decode(second["audio"].as_str().unwrap(), 64).unwrap(),
                vec![9, 8, 7, 6]
            );
            let _ = recv_until_close(&mut ws).await;
        })
    };
    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        )
        .with_max_utterance_bytes(4),
        RecordingTiming::new(),
    );
    let mut seen = Vec::new();
    client
        .wait_for(&mut seen, |e| {
            matches!(e, RealtimeEvent::SessionCreated { .. })
        })
        .await;
    client
        .send(RealtimeCommand::AppendAudio(vec![1, 2, 3, 4, 5, 6]))
        .await;
    let overflow = client
        .wait_for(&mut seen, |e| {
            matches!(
                e,
                RealtimeEvent::Error { code: Some(code), .. } if code == "audio_buffer_overflow"
            )
        })
        .await;
    assert!(matches!(overflow, RealtimeEvent::Error { .. }));
    client
        .send(RealtimeCommand::AppendAudio(vec![9, 8, 7, 6]))
        .await;
    client.send(RealtimeCommand::Close).await;
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();

    // Egress policy denies plaintext non-loopback before any socket is opened.
    let denied = test_config(
        RealtimeProvider::OpenAiRealtime,
        "ws://127.0.0.1:9/v1/realtime".into(),
    )
    .with_egress(EgressPolicy::strict());
    let client = spawn_session(denied, RecordingTiming::new());
    let mut seen = Vec::new();
    let err = client.finish(&mut seen).await.unwrap_err();
    assert!(matches!(err, LiveError::EgressDenied(_)), "got {err:?}");

    // Missing secret fails closed and debug output is redacted.
    let cfg = RealtimeConfig::new(
        RealtimeEndpoint::new(RealtimeProvider::OpenAiRealtime, "gpt-realtime"),
        SecretString::new("   "),
    );
    assert!(matches!(
        RealtimeSession::new(cfg),
        Err(LiveError::MissingSecret(_))
    ));
    let cfg = test_config(
        RealtimeProvider::OpenAiRealtime,
        "ws://127.0.0.1:9/v1/realtime".into(),
    );
    let debug = format!("{cfg:?}");
    assert!(!debug.contains(SECRET), "secret leaked in debug: {debug}");
    assert!(debug.contains("[REDACTED]"));
}

struct ScriptedPlanner {
    replies: VecDeque<Result<String, String>>,
    seen: Vec<String>,
}

impl ScriptedPlanner {
    fn new(replies: impl IntoIterator<Item = Result<&'static str, &'static str>>) -> Self {
        Self {
            replies: replies
                .into_iter()
                .map(|r| r.map(str::to_string).map_err(str::to_string))
                .collect(),
            seen: Vec::new(),
        }
    }
}

impl Planner for ScriptedPlanner {
    fn plan(&mut self, request: &PlanRequest<'_>) -> Result<String, String> {
        self.seen.push(request.instruction.to_string());
        self.replies
            .pop_front()
            .unwrap_or_else(|| Err("script exhausted".into()))
    }
}

#[tokio::test]
async fn session_bridge_agent_vertical_slice_over_mock_websocket() {
    let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
    let addr = listener.local_addr().unwrap();
    let server = {
        let listener = listener.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let first = recv_json(&mut ws).await;
            assert_eq!(first["type"], "session.update");
            send_json(&mut ws, json!({"type": "session.created"})).await;
            send_json(
                &mut ws,
                json!({"type": "response.created", "response": {"id": "r1"}}),
            )
            .await;
            send_json(
                &mut ws,
                json!({
                    "type": "response.audio.delta",
                    "response_id": "r1",
                    "item_id": "item-5",
                    "delta": base64_encode(&vec![4u8; 960]),
                }),
            )
            .await;
            let cancel = recv_json(&mut ws).await;
            assert_eq!(cancel["type"], "response.cancel");
            let truncate = recv_json(&mut ws).await;
            assert_eq!(truncate["type"], "conversation.item.truncate");
            assert_eq!(truncate["item_id"], "item-5");
            assert_eq!(truncate["audio_end_ms"], 20);
            send_json(
                &mut ws,
                json!({
                    "type": "conversation.item.input_audio_transcription.completed",
                    "item_id": "u1",
                    "transcript": "open settings",
                }),
            )
            .await;
            let leftovers = recv_until_close(&mut ws).await;
            assert!(leftovers.is_empty(), "unexpected frames: {leftovers:?}");
        })
    };

    let mut client = spawn_session(
        test_config(
            RealtimeProvider::OpenAiRealtime,
            format!("ws://{addr}/v1/realtime"),
        ),
        RecordingTiming::new(),
    );
    let gate = InputGate::new(GatingMode::Continuous, true, GateConfig::default(), None).unwrap();
    let pipeline = VoicePipeline::new(
        PipelineConfig::default(),
        Box::new(FakeStreamingAsr::new()),
        gate,
    );
    let mut bridge = VoiceBridge::new(
        VoiceBridgeConfig::default(),
        pipeline,
        Box::new(FakeTts::new()),
    );
    let mut seen = Vec::new();
    let mut audio_out = 0usize;
    let mut agent_turn = None;

    loop {
        let event = client.next_event(&mut seen).await;
        let is_audio = matches!(event, RealtimeEvent::AudioDelta { .. });
        for bridge_event in bridge.on_provider_event(event) {
            match bridge_event {
                VoiceBridgeEvent::AudioOut { .. } => audio_out += 1,
                VoiceBridgeEvent::AgentTurn(turn) => agent_turn = Some(turn),
                VoiceBridgeEvent::ProviderCommand(cmd) => client.send(cmd).await,
                _ => {}
            }
        }
        if is_audio {
            break;
        }
    }
    assert_eq!(audio_out, 1);

    // User speech barges in: bridge emits cancel/truncate, forwarded to the session.
    for bridge_event in bridge.on_provider_event(RealtimeEvent::SpeechStarted) {
        if let VoiceBridgeEvent::ProviderCommand(cmd) = bridge_event {
            client.send(cmd).await;
        }
    }

    while agent_turn.is_none() {
        let event = client.next_event(&mut seen).await;
        for bridge_event in bridge.on_provider_event(event) {
            match bridge_event {
                VoiceBridgeEvent::AgentTurn(turn) => agent_turn = Some(turn),
                VoiceBridgeEvent::ProviderCommand(cmd) => client.send(cmd).await,
                _ => {}
            }
        }
    }
    let turn = agent_turn.expect("agent turn from provider final transcript");
    assert_eq!(turn.text, "open settings");
    assert_eq!(turn.source, TranscriptSource::ProviderRealtime);

    let mut router = VoiceTurnRouter::new();
    let mut planner = ScriptedPlanner::new([Ok("say \"ok\"\ndone \"done\"")]);
    let exec = FakeExecutor::new();
    let mut sink = VecEventSink::new();
    let config = SessionConfig {
        mode: gd_protocol::Mode::Background,
        width: Some(1280),
        height: Some(800),
        limits: Default::default(),
        timeout_ms: Some(1_000),
    };
    let outcome =
        dispatch_voice_turn(&mut router, &mut planner, &exec, &config, &turn, &mut sink).await;
    match outcome {
        VoiceAgentOutcome::Agent(session) => {
            assert_eq!(session.stop, StopReason::Done);
            assert_eq!(session.done.as_deref(), Some("done"));
        }
        other => panic!("expected agent outcome, got {other:?}"),
    }
    assert_eq!(planner.seen, vec!["open settings"]);
    assert_eq!(exec.dispatched_ops(), vec!["control.say", "control.done"]);

    client.send(RealtimeCommand::Close).await;
    assert!(client.finish(&mut seen).await.is_ok());
    server.await.unwrap();
}

#[tokio::test]
async fn all_provider_adapters_normalize_events_over_websocket() {
    for provider in RealtimeProvider::ALL {
        let listener = Arc::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
        let addr = listener.local_addr().unwrap();
        let server = {
            let listener = listener.clone();
            tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut ws = accept_async(stream).await.unwrap();
                let first = recv_json(&mut ws).await;
                let expected_type = if provider == RealtimeProvider::SeedRealtime {
                    "session.config"
                } else {
                    "session.update"
                };
                assert_eq!(first["type"], expected_type);
                match provider {
                    RealtimeProvider::SeedRealtime => {
                        send_json(
                            &mut ws,
                            json!({"type": "session.config.ack", "session": {"id": "seed-1", "model": "seed-realtime"}}),
                        )
                        .await;
                        send_json(&mut ws, json!({"type": "vad.speech_started"})).await;
                        send_json(
                            &mut ws,
                            json!({"type": "transcript.partial", "role": "user", "item_id": "u1", "delta": "hey"}),
                        )
                        .await;
                        send_json(
                            &mut ws,
                            json!({"type": "transcript.final", "role": "user", "item_id": "u1", "text": "hey there"}),
                        )
                        .await;
                        send_json(
                            &mut ws,
                            json!({"type": "audio.output.delta", "delta": base64_encode(&[1, 2, 3])}),
                        )
                        .await;
                    }
                    _ => {
                        send_json(
                            &mut ws,
                            json!({"type": "session.created", "session": {"id": format!("{}-1", provider.id()), "model": provider.default_model()}}),
                        )
                        .await;
                        send_json(
                            &mut ws,
                            json!({"type": "input_audio_buffer.speech_started"}),
                        )
                        .await;
                        send_json(
                            &mut ws,
                            json!({"type": "conversation.item.input_audio_transcription.delta", "item_id": "u1", "delta": "hey"}),
                        )
                        .await;
                        send_json(
                            &mut ws,
                            json!({"type": "conversation.item.input_audio_transcription.completed", "item_id": "u1", "transcript": "hey there"}),
                        )
                        .await;
                        let audio_type = if provider == RealtimeProvider::QwenDirect {
                            "response.output_audio.delta"
                        } else {
                            "response.audio.delta"
                        };
                        send_json(
                            &mut ws,
                            json!({"type": audio_type, "delta": base64_encode(&[1, 2, 3])}),
                        )
                        .await;
                    }
                }
                let leftovers = recv_until_close(&mut ws).await;
                assert!(leftovers.is_empty(), "unexpected frames for {provider:?}");
            })
        };

        let mut client = spawn_session(
            test_config(provider, format!("ws://{addr}/rt")),
            RecordingTiming::new(),
        );
        let mut seen = Vec::new();
        client
            .wait_for(&mut seen, |e| matches!(e, RealtimeEvent::SpeechStarted))
            .await;
        client
            .wait_for(&mut seen, |e| {
                matches!(e, RealtimeEvent::UserTranscript { is_final: true, .. })
            })
            .await;
        client
            .wait_for(&mut seen, |e| matches!(e, RealtimeEvent::AudioDelta { .. }))
            .await;
        client.send(RealtimeCommand::Close).await;
        assert!(
            client.finish(&mut seen).await.is_ok(),
            "provider {provider:?} failed"
        );
        server.await.unwrap();

        assert!(seen.iter().any(|e| matches!(
            e,
            RealtimeEvent::SessionCreated {
                session_id: Some(_),
                ..
            }
        )));
        assert!(seen.iter().any(|e| matches!(
            e,
            RealtimeEvent::UserTranscript { text, is_final: false } if text == "hey"
        )));
        assert!(seen.iter().any(|e| matches!(
            e,
            RealtimeEvent::UserTranscript { text, is_final: true } if text == "hey there"
        )));
        assert!(seen.iter().any(|e| matches!(
            e,
            RealtimeEvent::AudioDelta { bytes, .. } if bytes == &vec![1u8, 2, 3]
        )));
    }
}
