//! WebSocket realtime session driver: handshake, session config, audio/event pump,
//! reconnect policy, mute/cancel, bounded buffers and secret redaction.
//!
//! The driver uses [`gd_model::transport::connect_websocket_with_egress`] so every
//! connection is checked against the workspace egress allowlist and requires
//! `wss://` outside explicit loopback tests. Provider traffic is encoded/decoded by
//! [`ProviderCodec`]; this module owns lifecycle semantics:
//! - 1 -> 2 -> 4 -> 8 -> 16 -> 32 s reconnect backoff, 30 s stable reset,
//! - no audio/transcript/tool replay or unconfirmed action resend on reconnect,
//! - auth failures stop immediately (no retry),
//! - muting cancels an in-flight response and retries,
//! - bounded inbound frames and utterance bytes, cooperative cancellation.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use gd_model::transport::{connect_websocket_with_egress, TransportError, WsStream};
use gd_model::{CancelToken, EgressPolicy, SecretString};
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

use crate::realtime::codec::{ProviderCodec, RealtimeCodec};
use crate::realtime::event::{
    is_auth_text, redact_message, InterruptReason, LiveError, LiveStopReason, RealtimeClientEvent,
    RealtimeCommand, RealtimeEndpoint, RealtimeEvent, RealtimeSessionConfig,
};
use crate::reconnect::ReconnectPolicy;
use crate::state::{LivePhase, LiveSessionState};

/// Default connect timeout for realtime WebSocket handshakes.
pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 10_000;
/// Default write timeout for outbound frames.
pub const DEFAULT_WRITE_TIMEOUT_MS: u64 = 10_000;
/// Default inbound JSON frame limit (1 MiB).
pub const DEFAULT_MAX_MESSAGE_BYTES: usize = 1_048_576;
/// Default utterance cap: 120 s of 24 kHz mono PCM16.
pub const DEFAULT_MAX_UTTERANCE_BYTES: usize = 5_760_000;
/// Default media rate for truncation math and STT alignment.
pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 24_000;

/// Full realtime session configuration.
#[derive(Debug, Clone)]
pub struct RealtimeConfig {
    pub endpoint: RealtimeEndpoint,
    pub session: RealtimeSessionConfig,
    pub secret: SecretString,
    pub egress: EgressPolicy,
    pub connect_timeout_ms: u64,
    pub write_timeout_ms: u64,
    pub max_message_bytes: usize,
    pub max_utterance_bytes: usize,
    pub sample_rate_hz: u32,
    pub reconnect: ReconnectPolicy,
    /// `None` = keep retrying with backoff until cancel/mute; `Some(n)` caps attempts.
    pub max_attempts: Option<u8>,
}

impl RealtimeConfig {
    pub fn new(endpoint: RealtimeEndpoint, secret: SecretString) -> Self {
        let egress = endpoint.egress_policy();
        let session = RealtimeSessionConfig::new(endpoint.model.clone());
        Self {
            endpoint,
            session,
            secret,
            egress,
            connect_timeout_ms: DEFAULT_CONNECT_TIMEOUT_MS,
            write_timeout_ms: DEFAULT_WRITE_TIMEOUT_MS,
            max_message_bytes: DEFAULT_MAX_MESSAGE_BYTES,
            max_utterance_bytes: DEFAULT_MAX_UTTERANCE_BYTES,
            sample_rate_hz: DEFAULT_SAMPLE_RATE_HZ,
            reconnect: ReconnectPolicy::default(),
            max_attempts: None,
        }
    }

    pub fn with_session(mut self, session: RealtimeSessionConfig) -> Self {
        self.session = session;
        self
    }

    pub fn with_egress(mut self, egress: EgressPolicy) -> Self {
        self.egress = egress;
        self
    }

    pub fn with_reconnect(mut self, reconnect: ReconnectPolicy) -> Self {
        self.reconnect = reconnect;
        self
    }

    pub fn with_max_attempts(mut self, max_attempts: Option<u8>) -> Self {
        self.max_attempts = max_attempts;
        self
    }

    pub fn with_max_message_bytes(mut self, max_message_bytes: usize) -> Self {
        self.max_message_bytes = max_message_bytes;
        self
    }

    pub fn with_max_utterance_bytes(mut self, max_utterance_bytes: usize) -> Self {
        self.max_utterance_bytes = max_utterance_bytes;
        self
    }

    pub fn with_connect_timeout_ms(mut self, connect_timeout_ms: u64) -> Self {
        self.connect_timeout_ms = connect_timeout_ms;
        self
    }

    pub fn with_write_timeout_ms(mut self, write_timeout_ms: u64) -> Self {
        self.write_timeout_ms = write_timeout_ms;
        self
    }

    pub fn with_sample_rate_hz(mut self, sample_rate_hz: u32) -> Self {
        self.sample_rate_hz = sample_rate_hz;
        self
    }

    pub fn validate(&self) -> Result<(), LiveError> {
        self.endpoint.validate()?;
        self.session.validate()?;
        if self.secret.is_empty() {
            return Err(LiveError::MissingSecret(
                self.endpoint.api_key_env_names().join(" or "),
            ));
        }
        if self
            .secret
            .expose()
            .bytes()
            .any(|b| b == b'\r' || b == b'\n')
        {
            return Err(LiveError::Config(
                "secret contains invalid header characters".into(),
            ));
        }
        if self.max_message_bytes == 0 {
            return Err(LiveError::Config(
                "max_message_bytes must be greater than zero".into(),
            ));
        }
        if self.max_utterance_bytes < 2 || self.max_utterance_bytes % 2 != 0 {
            return Err(LiveError::Config(
                "max_utterance_bytes must be a positive even PCM16 byte count".into(),
            ));
        }
        if self.sample_rate_hz == 0 || self.sample_rate_hz > 192_000 {
            return Err(LiveError::Config("invalid sample_rate_hz".into()));
        }
        if self.connect_timeout_ms == 0 || self.write_timeout_ms == 0 {
            return Err(LiveError::Config(
                "connect/write timeouts must be greater than zero".into(),
            ));
        }
        Ok(())
    }

    fn headers(&self) -> Vec<(&'static str, String)> {
        vec![("authorization", format!("Bearer {}", self.secret.expose()))]
    }
}

/// Injectable clock/sleep for deterministic reconnect tests.
pub trait RealtimeTiming: Send + Sync {
    fn now_ms(&self) -> u64;
    fn sleep(&self, delay_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

/// Real wall-clock timing backed by `tokio::time`.
#[derive(Debug)]
pub struct SystemTiming {
    origin: Instant,
}

impl Default for SystemTiming {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemTiming {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl RealtimeTiming for SystemTiming {
    fn now_ms(&self) -> u64 {
        self.origin.elapsed().as_millis() as u64
    }

    fn sleep(&self, delay_ms: u64) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        })
    }
}

fn map_connect_error(err: TransportError, secret: &SecretString) -> LiveError {
    let message = redact_message(&err.to_string(), secret);
    match err {
        TransportError::EgressDenied(_) => LiveError::EgressDenied(message),
        TransportError::InvalidUrl(_) => LiveError::InvalidEndpoint(message),
        TransportError::Timeout => LiveError::ConnectTimeout,
        TransportError::MissingSecret { .. } => LiveError::MissingSecret(message),
        _ => {
            if is_auth_text(&message) {
                LiveError::AuthFailed(message)
            } else {
                LiveError::ConnectFailed(message)
            }
        }
    }
}

fn redact_event(event: RealtimeEvent, secret: &SecretString) -> RealtimeEvent {
    match event {
        RealtimeEvent::Error { code, message } => RealtimeEvent::Error {
            code: code.map(|code| redact_message(&code, secret)),
            message: redact_message(&message, secret),
        },
        RealtimeEvent::Closed { code, reason } => RealtimeEvent::Closed {
            code,
            reason: redact_message(&reason, secret),
        },
        other => other,
    }
}

/// One authorized WebSocket connection with a bound codec and frame limits.
pub struct RealtimeConnection {
    stream: WsStream,
    codec: ProviderCodec,
    secret: SecretString,
    max_message_bytes: usize,
    write_timeout_ms: u64,
}

impl fmt::Debug for RealtimeConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RealtimeConnection")
            .field("provider", &self.codec.provider())
            .field("max_message_bytes", &self.max_message_bytes)
            .field("secret", &self.secret)
            .finish()
    }
}

impl RealtimeConnection {
    /// Validate config, enforce egress, and perform the WebSocket handshake.
    pub async fn connect(cfg: &RealtimeConfig, cancel: &CancelToken) -> Result<Self, LiveError> {
        cfg.validate()?;
        if cancel.is_cancelled() {
            return Err(LiveError::Cancelled);
        }
        let headers = cfg.headers();
        let header_refs: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let provider = Some(cfg.endpoint.provider.egress_provider());
        let connect =
            connect_websocket_with_egress(&cfg.endpoint.url, &header_refs, provider, &cfg.egress);
        let connected = tokio::select! {
            _ = cancel.cancelled() => return Err(LiveError::Cancelled),
            result = timeout(Duration::from_millis(cfg.connect_timeout_ms), connect) => {
                match result {
                    Err(_) => return Err(LiveError::ConnectTimeout),
                    Ok(Ok(stream)) => stream,
                    Ok(Err(err)) => return Err(map_connect_error(err, &cfg.secret)),
                }
            }
        };
        Ok(Self {
            stream: connected,
            codec: ProviderCodec::new(cfg.endpoint.provider),
            secret: cfg.secret.clone(),
            max_message_bytes: cfg.max_message_bytes,
            write_timeout_ms: cfg.write_timeout_ms,
        })
    }

    /// Encode and send one protocol-neutral client event.
    pub async fn send_event(&mut self, event: &RealtimeClientEvent) -> Result<(), LiveError> {
        let frames = self
            .codec
            .encode(event)
            .map_err(|e| LiveError::Protocol(redact_message(&e.to_string(), &self.secret)))?;
        for frame in frames {
            let text = frame.to_string();
            let send = self.stream.send(Message::Text(text.into()));
            match timeout(Duration::from_millis(self.write_timeout_ms), send).await {
                Err(_) => return Err(LiveError::WebSocket("write timeout".into())),
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    return Err(LiveError::WebSocket(redact_message(
                        &err.to_string(),
                        &self.secret,
                    )))
                }
            }
        }
        Ok(())
    }

    /// Read the next non-empty batch of normalized events; `None` on EOF.
    pub async fn next_events(
        &mut self,
        cancel: &CancelToken,
    ) -> Result<Option<Vec<RealtimeEvent>>, LiveError> {
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err(LiveError::Cancelled),
                next = self.stream.next() => next,
            };
            match next {
                None => return Ok(None),
                Some(Err(err)) => {
                    let message = redact_message(&err.to_string(), &self.secret);
                    if is_auth_text(&message) {
                        return Err(LiveError::AuthFailed(message));
                    }
                    return Err(LiveError::WebSocket(message));
                }
                Some(Ok(Message::Text(text))) => {
                    let frame = text.as_str();
                    if frame.len() > self.max_message_bytes {
                        return Err(LiveError::MessageTooLarge {
                            bytes: frame.len(),
                            max: self.max_message_bytes,
                        });
                    }
                    let events = self.codec.decode(frame).map_err(|err| {
                        LiveError::Protocol(redact_message(&err.to_string(), &self.secret))
                    })?;
                    if events.is_empty() {
                        continue;
                    }
                    let events = events
                        .into_iter()
                        .map(|event| redact_event(event, &self.secret))
                        .collect();
                    return Ok(Some(events));
                }
                Some(Ok(Message::Binary(bytes))) => {
                    return Err(LiveError::Protocol(format!(
                        "unexpected binary frame ({} bytes)",
                        bytes.len()
                    )));
                }
                Some(Ok(Message::Close(frame))) => {
                    let (code, reason) = match frame {
                        Some(frame) => (
                            Some(u16::from(frame.code)),
                            redact_message(frame.reason.as_str(), &self.secret),
                        ),
                        None => (None, String::new()),
                    };
                    return Ok(Some(vec![RealtimeEvent::Closed { code, reason }]));
                }
                Some(Ok(_)) => continue,
            }
        }
    }

    /// Best-effort close handshake.
    pub async fn close(&mut self) {
        let _ = timeout(Duration::from_millis(500), self.stream.close(None)).await;
    }
}

struct RunVars {
    state: LiveSessionState,
    policy: ReconnectPolicy,
    session: RealtimeSessionConfig,
    muted: bool,
    utterance_bytes: usize,
    active_response: Option<String>,
    last_item_id: Option<String>,
    assistant_audio_bytes: u64,
    last_attempt: u8,
    last_phase: LivePhase,
}

impl RunVars {
    fn new(cfg: &RealtimeConfig) -> Self {
        let policy = ReconnectPolicy {
            attempts: 0,
            last_stable_at_ms: None,
            ..cfg.reconnect
        };
        Self {
            state: LiveSessionState::new(),
            policy,
            session: cfg.session.clone(),
            muted: false,
            utterance_bytes: 0,
            active_response: None,
            last_item_id: None,
            assistant_audio_bytes: 0,
            last_attempt: 0,
            last_phase: LivePhase::Idle,
        }
    }

    fn phase_changed(&mut self) -> Option<LivePhase> {
        let current = self.state.phase();
        if current != self.last_phase {
            self.last_phase = current;
            Some(current)
        } else {
            None
        }
    }

    fn clear_playback(&mut self) {
        self.active_response = None;
        self.last_item_id = None;
        self.assistant_audio_bytes = 0;
    }

    fn assistant_audio_ms(&self, cfg: &RealtimeConfig) -> u64 {
        let samples = self.assistant_audio_bytes / 2;
        samples.saturating_mul(1000) / u64::from(cfg.sample_rate_hz.max(1))
    }
}

enum CommandFlow {
    Continue,
    Stop(LiveStopReason),
}

enum InboundFlow {
    Continue,
    Reconnect,
    AuthFail,
}

enum Backoff {
    Continue,
    Stop,
}

enum LoopInput {
    Cancel,
    Command(Option<RealtimeCommand>),
    Inbound(Result<Option<Vec<RealtimeEvent>>, LiveError>),
}

async fn emit(events: &mpsc::Sender<RealtimeEvent>, event: RealtimeEvent) -> Result<(), LiveError> {
    events.send(event).await.map_err(|_| LiveError::Cancelled)
}

/// Realtime session runner. Create once per session and call [`Self::run`].
pub struct RealtimeSession {
    cfg: RealtimeConfig,
    timing: Box<dyn RealtimeTiming>,
}

impl fmt::Debug for RealtimeSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RealtimeSession")
            .field("config", &self.cfg)
            .finish()
    }
}

impl RealtimeSession {
    pub fn new(cfg: RealtimeConfig) -> Result<Self, LiveError> {
        cfg.validate()?;
        Ok(Self {
            cfg,
            timing: Box::new(SystemTiming::new()),
        })
    }

    /// Inject a deterministic clock/sleeper (tests).
    pub fn with_timing(mut self, timing: Box<dyn RealtimeTiming>) -> Self {
        self.timing = timing;
        self
    }

    pub fn config(&self) -> &RealtimeConfig {
        &self.cfg
    }

    /// Run until canceled, muted+disconnected, closed, or an unrecoverable error.
    ///
    /// Commands are consumed from `commands`; normalized events are sent to the
    /// bounded `events` channel. Reconnect backoff comes from the configured
    /// [`ReconnectPolicy`]; disconnects never replay queued audio/tool/history.
    pub async fn run(
        &self,
        commands: &mut mpsc::Receiver<RealtimeCommand>,
        events: &mpsc::Sender<RealtimeEvent>,
        cancel: &CancelToken,
    ) -> Result<(), LiveError> {
        self.cfg.validate()?;
        let mut vars = RunVars::new(&self.cfg);
        loop {
            if cancel.is_cancelled() {
                self.stop_session(&mut vars, events, LiveStopReason::Cancelled)
                    .await;
                return Ok(());
            }
            if vars.muted {
                self.stop_session(&mut vars, events, LiveStopReason::Muted)
                    .await;
                return Ok(());
            }
            if !vars.state.connect() {
                self.stop_session(&mut vars, events, LiveStopReason::Closed)
                    .await;
                return Ok(());
            }
            if let Some(phase) = vars.phase_changed() {
                emit(events, RealtimeEvent::Phase { phase }).await?;
            }

            let mut conn = match RealtimeConnection::connect(&self.cfg, cancel).await {
                Ok(conn) => conn,
                Err(err) => {
                    if matches!(err, LiveError::Cancelled) {
                        self.stop_session(&mut vars, events, LiveStopReason::Cancelled)
                            .await;
                        return Ok(());
                    }
                    let _ = emit(
                        events,
                        RealtimeEvent::Error {
                            code: Some("connect_failed".into()),
                            message: err.to_string(),
                        },
                    )
                    .await;
                    if err.is_auth() {
                        self.stop_session(&mut vars, events, LiveStopReason::AuthFailed)
                            .await;
                        return Err(err);
                    }
                    if !err.retryable() {
                        self.stop_session(&mut vars, events, LiveStopReason::Closed)
                            .await;
                        return Err(err);
                    }
                    match self
                        .backoff_wait(&mut vars, commands, events, cancel)
                        .await?
                    {
                        Backoff::Continue => continue,
                        Backoff::Stop => return Ok(()),
                    }
                }
            };

            // Connected: reset per-connection state, note stability and re-send
            // only the session config (never replayed audio/history/tools).
            vars.state.connected();
            let now = self.timing.now_ms();
            vars.state.note_stable(now);
            vars.policy.note_stable(now);
            if let Some(phase) = vars.phase_changed() {
                emit(events, RealtimeEvent::Phase { phase }).await?;
            }
            if vars.last_attempt > 0 {
                let attempt = vars.last_attempt;
                vars.last_attempt = 0;
                emit(events, RealtimeEvent::Reconnected { attempt }).await?;
            }
            vars.utterance_bytes = 0;
            vars.clear_playback();

            let update = RealtimeClientEvent::SessionUpdate {
                session: vars.session.clone(),
            };
            if let Err(err) = conn.send_event(&update).await {
                if matches!(err, LiveError::Cancelled) {
                    self.stop_session(&mut vars, events, LiveStopReason::Cancelled)
                        .await;
                    return Ok(());
                }
                let _ = emit(
                    events,
                    RealtimeEvent::Error {
                        code: Some("session_update_failed".into()),
                        message: err.to_string(),
                    },
                )
                .await;
                conn.close().await;
                if vars.muted {
                    self.stop_session(&mut vars, events, LiveStopReason::Muted)
                        .await;
                    return Ok(());
                }
                match self
                    .backoff_wait(&mut vars, commands, events, cancel)
                    .await?
                {
                    Backoff::Continue => continue,
                    Backoff::Stop => return Ok(()),
                }
            }

            'session: loop {
                let input = tokio::select! {
                    _ = cancel.cancelled() => LoopInput::Cancel,
                    cmd = commands.recv() => LoopInput::Command(cmd),
                    next = conn.next_events(cancel) => LoopInput::Inbound(next),
                };
                match input {
                    LoopInput::Cancel => {
                        conn.close().await;
                        self.stop_session(&mut vars, events, LiveStopReason::Cancelled)
                            .await;
                        return Ok(());
                    }
                    LoopInput::Command(None) => {
                        conn.close().await;
                        self.stop_session(&mut vars, events, LiveStopReason::Closed)
                            .await;
                        return Ok(());
                    }
                    LoopInput::Command(Some(cmd)) => {
                        match self
                            .handle_command(cmd, &mut conn, &mut vars, events, cancel)
                            .await
                        {
                            Ok(CommandFlow::Continue) => {}
                            Ok(CommandFlow::Stop(reason)) => {
                                conn.close().await;
                                self.stop_session(&mut vars, events, reason).await;
                                return Ok(());
                            }
                            Err(err) => {
                                if matches!(err, LiveError::Cancelled) {
                                    conn.close().await;
                                    self.stop_session(&mut vars, events, LiveStopReason::Cancelled)
                                        .await;
                                    return Ok(());
                                }
                                let _ = emit(
                                    events,
                                    RealtimeEvent::Error {
                                        code: Some("send_failed".into()),
                                        message: err.to_string(),
                                    },
                                )
                                .await;
                                break 'session;
                            }
                        }
                    }
                    LoopInput::Inbound(Ok(None)) => break 'session,
                    LoopInput::Inbound(Ok(Some(incoming))) => {
                        let now = self.timing.now_ms();
                        vars.state.note_stable(now);
                        vars.policy.note_stable(now);
                        for event in incoming {
                            match self
                                .handle_inbound(event, &mut conn, &mut vars, events)
                                .await
                            {
                                Ok(InboundFlow::Continue) => {}
                                Ok(InboundFlow::Reconnect) => break 'session,
                                Ok(InboundFlow::AuthFail) => {
                                    conn.close().await;
                                    self.stop_session(
                                        &mut vars,
                                        events,
                                        LiveStopReason::AuthFailed,
                                    )
                                    .await;
                                    return Err(LiveError::AuthFailed(
                                        "provider rejected credentials".into(),
                                    ));
                                }
                                Err(err) => {
                                    if matches!(err, LiveError::Cancelled) {
                                        conn.close().await;
                                        self.stop_session(
                                            &mut vars,
                                            events,
                                            LiveStopReason::Cancelled,
                                        )
                                        .await;
                                        return Ok(());
                                    }
                                    let _ = emit(
                                        events,
                                        RealtimeEvent::Error {
                                            code: Some("send_failed".into()),
                                            message: err.to_string(),
                                        },
                                    )
                                    .await;
                                    break 'session;
                                }
                            }
                        }
                    }
                    LoopInput::Inbound(Err(LiveError::Cancelled)) => {
                        conn.close().await;
                        self.stop_session(&mut vars, events, LiveStopReason::Cancelled)
                            .await;
                        return Ok(());
                    }
                    LoopInput::Inbound(Err(err)) => {
                        let _ = emit(
                            events,
                            RealtimeEvent::Error {
                                code: Some("websocket_error".into()),
                                message: err.to_string(),
                            },
                        )
                        .await;
                        if err.is_auth() {
                            conn.close().await;
                            self.stop_session(&mut vars, events, LiveStopReason::AuthFailed)
                                .await;
                            return Err(err);
                        }
                        if !err.retryable() {
                            conn.close().await;
                            self.stop_session(&mut vars, events, LiveStopReason::ProtocolError)
                                .await;
                            return Err(err);
                        }
                        break 'session;
                    }
                }
            }

            conn.close().await;
            if cancel.is_cancelled() {
                self.stop_session(&mut vars, events, LiveStopReason::Cancelled)
                    .await;
                return Ok(());
            }
            if vars.muted {
                self.stop_session(&mut vars, events, LiveStopReason::Muted)
                    .await;
                return Ok(());
            }
            let now = self.timing.now_ms();
            vars.state.note_stable(now);
            vars.policy.note_stable(now);
            match self
                .backoff_wait(&mut vars, commands, events, cancel)
                .await?
            {
                Backoff::Continue => continue,
                Backoff::Stop => return Ok(()),
            }
        }
    }

    async fn stop_session(
        &self,
        vars: &mut RunVars,
        events: &mpsc::Sender<RealtimeEvent>,
        reason: LiveStopReason,
    ) {
        vars.state.stop();
        if let Some(phase) = vars.phase_changed() {
            let _ = events.send(RealtimeEvent::Phase { phase }).await;
        }
        let _ = events.send(RealtimeEvent::Stopped { reason }).await;
    }

    async fn backoff_wait(
        &self,
        vars: &mut RunVars,
        commands: &mut mpsc::Receiver<RealtimeCommand>,
        events: &mpsc::Sender<RealtimeEvent>,
        cancel: &CancelToken,
    ) -> Result<Backoff, LiveError> {
        let attempt = vars.policy.attempts.saturating_add(1);
        if let Some(max) = self.cfg.max_attempts {
            if attempt > max {
                let _ = emit(
                    events,
                    RealtimeEvent::Error {
                        code: Some("reconnect_exhausted".into()),
                        message: format!(
                            "reconnect exhausted after {} attempts",
                            vars.policy.attempts
                        ),
                    },
                )
                .await;
                self.stop_session(vars, events, LiveStopReason::MaxAttempts)
                    .await;
                return Err(LiveError::ReconnectExhausted {
                    attempts: vars.policy.attempts,
                });
            }
        }
        let delay = vars.policy.next_delay();
        vars.last_attempt = attempt;
        emit(
            events,
            RealtimeEvent::Reconnecting {
                attempt,
                delay_ms: delay,
                revalidate: true,
                replay: false,
            },
        )
        .await?;
        vars.state.dropped();
        if let Some(phase) = vars.phase_changed() {
            emit(events, RealtimeEvent::Phase { phase }).await?;
        }
        let sleep = self.timing.sleep(delay);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => return Ok(Backoff::Continue),
                _ = cancel.cancelled() => {
                    self.stop_session(vars, events, LiveStopReason::Cancelled).await;
                    return Ok(Backoff::Stop);
                }
                cmd = commands.recv() => match cmd {
                    None => {
                        self.stop_session(vars, events, LiveStopReason::Closed).await;
                        return Ok(Backoff::Stop);
                    }
                    Some(RealtimeCommand::SetMuted(true)) => {
                        vars.muted = true;
                        self.stop_session(vars, events, LiveStopReason::Muted).await;
                        return Ok(Backoff::Stop);
                    }
                    Some(RealtimeCommand::Close) => {
                        self.stop_session(vars, events, LiveStopReason::Closed).await;
                        return Ok(Backoff::Stop);
                    }
                    Some(RealtimeCommand::SetMuted(false)) => vars.muted = false,
                    // Never replay audio/tool calls/history across a reconnect.
                    Some(_) => {}
                }
            }
        }
    }

    async fn handle_command(
        &self,
        command: RealtimeCommand,
        conn: &mut RealtimeConnection,
        vars: &mut RunVars,
        events: &mpsc::Sender<RealtimeEvent>,
        cancel: &CancelToken,
    ) -> Result<CommandFlow, LiveError> {
        if cancel.is_cancelled() {
            return Err(LiveError::Cancelled);
        }
        match command {
            RealtimeCommand::UpdateSession(session) => {
                if let Err(err) = session.validate() {
                    emit(
                        events,
                        RealtimeEvent::Error {
                            code: Some("invalid_session".into()),
                            message: err.to_string(),
                        },
                    )
                    .await?;
                    return Ok(CommandFlow::Continue);
                }
                conn.send_event(&RealtimeClientEvent::SessionUpdate {
                    session: session.clone(),
                })
                .await?;
                vars.session = session;
            }
            RealtimeCommand::AppendAudio(pcm) => {
                if vars.muted {
                    return Ok(CommandFlow::Continue);
                }
                if pcm.is_empty() || pcm.len() % 2 != 0 {
                    emit(
                        events,
                        RealtimeEvent::Error {
                            code: Some("invalid_audio".into()),
                            message: "pcm16 append requires non-empty even-length bytes".into(),
                        },
                    )
                    .await?;
                    return Ok(CommandFlow::Continue);
                }
                if vars.utterance_bytes.saturating_add(pcm.len()) > self.cfg.max_utterance_bytes {
                    emit(
                        events,
                        RealtimeEvent::Error {
                            code: Some("audio_buffer_overflow".into()),
                            message: format!(
                                "utterance exceeds {} bytes (120 s limit)",
                                self.cfg.max_utterance_bytes
                            ),
                        },
                    )
                    .await?;
                    return Ok(CommandFlow::Continue);
                }
                let len = pcm.len();
                conn.send_event(&RealtimeClientEvent::AudioAppend { pcm })
                    .await?;
                vars.utterance_bytes = vars.utterance_bytes.saturating_add(len);
            }
            RealtimeCommand::CommitAudio => {
                conn.send_event(&RealtimeClientEvent::AudioCommit).await?;
                vars.utterance_bytes = 0;
            }
            RealtimeCommand::CreateResponse => {
                conn.send_event(&RealtimeClientEvent::ResponseCreate)
                    .await?;
            }
            RealtimeCommand::CancelResponse {
                item_id,
                audio_end_ms,
            } => {
                let item = item_id.or_else(|| vars.last_item_id.clone());
                let end = audio_end_ms.unwrap_or_else(|| vars.assistant_audio_ms(&self.cfg));
                conn.send_event(&RealtimeClientEvent::ResponseCancel)
                    .await?;
                if let Some(item_id) = item {
                    conn.send_event(&RealtimeClientEvent::ItemTruncate {
                        item_id,
                        content_index: 0,
                        audio_end_ms: end,
                    })
                    .await?;
                }
                vars.clear_playback();
                emit(
                    events,
                    RealtimeEvent::Interrupted {
                        reason: InterruptReason::BargeIn,
                    },
                )
                .await?;
            }
            RealtimeCommand::ToolResult { call_id, output } => {
                conn.send_event(&RealtimeClientEvent::ToolResult { call_id, output })
                    .await?;
            }
            RealtimeCommand::SetMuted(muted) => {
                vars.muted = muted;
                if muted && vars.is_playing() {
                    let item = vars.last_item_id.clone();
                    let end = vars.assistant_audio_ms(&self.cfg);
                    conn.send_event(&RealtimeClientEvent::ResponseCancel)
                        .await?;
                    if let Some(item_id) = item {
                        conn.send_event(&RealtimeClientEvent::ItemTruncate {
                            item_id,
                            content_index: 0,
                            audio_end_ms: end,
                        })
                        .await?;
                    }
                    vars.clear_playback();
                    emit(
                        events,
                        RealtimeEvent::Interrupted {
                            reason: InterruptReason::Muted,
                        },
                    )
                    .await?;
                }
            }
            RealtimeCommand::Close => return Ok(CommandFlow::Stop(LiveStopReason::Closed)),
        }
        Ok(CommandFlow::Continue)
    }

    async fn interrupt_playing(
        &self,
        conn: &mut RealtimeConnection,
        vars: &mut RunVars,
        events: &mpsc::Sender<RealtimeEvent>,
        reason: InterruptReason,
    ) -> Result<(), LiveError> {
        if !vars.is_playing() {
            return Ok(());
        }
        let item = vars.last_item_id.clone();
        let end = vars.assistant_audio_ms(&self.cfg);
        conn.send_event(&RealtimeClientEvent::ResponseCancel)
            .await?;
        if let Some(item_id) = item {
            conn.send_event(&RealtimeClientEvent::ItemTruncate {
                item_id,
                content_index: 0,
                audio_end_ms: end,
            })
            .await?;
        }
        vars.clear_playback();
        emit(events, RealtimeEvent::Interrupted { reason }).await?;
        Ok(())
    }

    async fn handle_inbound(
        &self,
        event: RealtimeEvent,
        conn: &mut RealtimeConnection,
        vars: &mut RunVars,
        events: &mpsc::Sender<RealtimeEvent>,
    ) -> Result<InboundFlow, LiveError> {
        match event {
            RealtimeEvent::SpeechStarted => {
                emit(events, RealtimeEvent::SpeechStarted).await?;
                self.interrupt_playing(conn, vars, events, InterruptReason::BargeIn)
                    .await?;
            }
            RealtimeEvent::AudioDelta {
                bytes,
                response_id,
                item_id,
            } => {
                if response_id.is_some() && vars.active_response.is_none() {
                    vars.active_response = response_id.clone();
                }
                if item_id.is_some() {
                    vars.last_item_id = item_id.clone();
                }
                vars.assistant_audio_bytes = vars
                    .assistant_audio_bytes
                    .saturating_add(bytes.len() as u64);
                vars.state.play();
                if let Some(phase) = vars.phase_changed() {
                    emit(events, RealtimeEvent::Phase { phase }).await?;
                }
                emit(
                    events,
                    RealtimeEvent::AudioDelta {
                        bytes,
                        response_id,
                        item_id,
                    },
                )
                .await?;
            }
            RealtimeEvent::ResponseStarted { response_id } => {
                vars.active_response = response_id;
                vars.assistant_audio_bytes = 0;
                vars.last_item_id = None;
                emit(
                    events,
                    RealtimeEvent::ResponseStarted {
                        response_id: vars.active_response.clone(),
                    },
                )
                .await?;
            }
            RealtimeEvent::ResponseDone {
                response_id,
                status,
            } => {
                vars.clear_playback();
                emit(
                    events,
                    RealtimeEvent::ResponseDone {
                        response_id,
                        status,
                    },
                )
                .await?;
            }
            RealtimeEvent::ToolCallDelta { .. } | RealtimeEvent::ToolCall { .. } => {
                vars.state.act();
                if let Some(phase) = vars.phase_changed() {
                    emit(events, RealtimeEvent::Phase { phase }).await?;
                }
                emit(events, event).await?;
            }
            RealtimeEvent::Interrupted { reason } => {
                vars.clear_playback();
                emit(events, RealtimeEvent::Interrupted { reason }).await?;
            }
            RealtimeEvent::Error { code, message } => {
                let auth = is_auth_text(&message)
                    || code.as_deref().is_some_and(|c| {
                        is_auth_text(c)
                            || c.eq_ignore_ascii_case("invalid_api_key")
                            || c.eq_ignore_ascii_case("authentication_error")
                    });
                emit(
                    events,
                    RealtimeEvent::Error {
                        code: code.clone(),
                        message,
                    },
                )
                .await?;
                if auth {
                    return Ok(InboundFlow::AuthFail);
                }
            }
            RealtimeEvent::Closed { code, reason } => {
                let auth = is_auth_text(&reason) || matches!(code, Some(4001 | 4003 | 1008));
                emit(
                    events,
                    RealtimeEvent::Closed {
                        code,
                        reason: reason.clone(),
                    },
                )
                .await?;
                return Ok(if auth {
                    InboundFlow::AuthFail
                } else {
                    InboundFlow::Reconnect
                });
            }
            other => emit(events, other).await?,
        }
        Ok(InboundFlow::Continue)
    }
}

impl RunVars {
    fn is_playing(&self) -> bool {
        self.active_response.is_some()
            || self.assistant_audio_bytes > 0
            || self.last_item_id.is_some()
    }
}
