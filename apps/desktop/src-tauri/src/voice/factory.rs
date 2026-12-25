//! Production voice engine factory: helper endpoint/auth -> owner-only Unix
//! transport -> BYOK cloud STT (`OpenAiCompatibleStt` + `BatchSttAsr`) ->
//! `VoiceRunner` (helper audio capture + AVSpeech TTS/playback).
//!
//! Construction never opens a network connection to the STT provider and never
//! logs or echoes secrets. Failures are structured 503s with stable codes.

use std::path::PathBuf;
use std::time::Duration;

use crate::helper::{redact_token, SharedHelperAuth};
use crate::probe::{self, HelperHealth};
use crate::session::redact::Redactor;
use crate::voice::config::{build_openai_stt, resolve_stt_provider, EnvLookup};
use crate::voice::engine::{build_pipeline, build_runner, VoiceEngine};
use crate::voice::error::VoiceError;
use crate::voice::types::{ValidatedStart, VoiceStartRequest};

pub const HELPER_PROBE_TIMEOUT: Duration = Duration::from_millis(750);
const MAX_HELPER_ERROR_CHARS: usize = 256;

/// Dependencies for [`build_production_engine`] (production derives defaults
/// from `SharedHelperAuth`, `probe::default_helper_socket_path` and
/// `probe::env_helper_token`; tests inject explicit paths/env maps).
#[derive(Clone)]
pub struct ProductionOptions {
    pub auth: SharedHelperAuth,
    pub config_path: Option<PathBuf>,
    pub env: EnvLookup,
    pub default_socket: Option<PathBuf>,
    pub env_token: Option<String>,
    pub probe_timeout: Duration,
}

/// Resolve the helper socket/token: shared in-memory auth first, otherwise the
/// env/default socket plus `GOLDENDIVE_HELPER_TOKEN` (same as the session runtime).
pub fn resolve_helper_endpoint(
    auth: &SharedHelperAuth,
    default_socket: Option<PathBuf>,
    env_token: Option<String>,
) -> Result<(PathBuf, Option<String>), VoiceError> {
    if let Some(helper) = auth.snapshot() {
        return Ok((helper.socket_path, Some(helper.token)));
    }
    let socket = default_socket.ok_or_else(|| {
        VoiceError::unavailable(
            "helper_unavailable",
            "helper socket path unavailable: HOME is not set and no socket override was given",
        )
    })?;
    let token = env_token
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty());
    Ok((socket, token))
}

fn sanitize_helper_detail(text: &str, token: Option<&str>) -> String {
    let redacted = token
        .map(|token| redact_token(text, token))
        .unwrap_or_else(|| text.to_string());
    Redactor::default().sanitize_bounded(&redacted, MAX_HELPER_ERROR_CHARS)
}

/// Read-only helper health probe using the shared in-memory auth (falling back
/// to env/default socket semantics).
pub fn production_helper_probe(auth: &SharedHelperAuth) -> HelperHealth {
    match resolve_helper_endpoint(
        auth,
        probe::default_helper_socket_path(),
        probe::env_helper_token(),
    ) {
        Ok((socket, token)) => {
            probe::probe_helper_path_with_timeout(&socket, token.as_deref(), HELPER_PROBE_TIMEOUT)
        }
        Err(error) => probe::helper_unavailable("unavailable", error.message, "", false),
    }
}

/// Construct the production voice engine for one start request.
pub fn build_production_engine(
    options: &ProductionOptions,
    request: &VoiceStartRequest,
) -> Result<Box<dyn VoiceEngine>, VoiceError> {
    let validated = request.validate()?;
    let (socket, token) = resolve_helper_endpoint(
        &options.auth,
        options.default_socket.clone(),
        options.env_token.clone(),
    )?;
    let health =
        probe::probe_helper_path_with_timeout(&socket, token.as_deref(), options.probe_timeout);
    if !health.available {
        let detail = sanitize_helper_detail(&health.detail, token.as_deref());
        return Err(VoiceError::unavailable(
            "helper_unavailable",
            format!(
                "helper unavailable at {} ({}): {detail}",
                socket.display(),
                health.code
            ),
        ));
    }
    #[cfg(unix)]
    {
        build_unix_engine(options, &validated, &socket, token.as_deref())
    }
    #[cfg(not(unix))]
    {
        let _ = (options, &validated, &socket, token);
        Err(VoiceError::unavailable(
            "helper_unavailable",
            "helper socket transport is only supported on Unix",
        ))
    }
}

#[cfg(unix)]
fn build_unix_engine(
    options: &ProductionOptions,
    validated: &ValidatedStart,
    socket: &std::path::Path,
    token: Option<&str>,
) -> Result<Box<dyn VoiceEngine>, VoiceError> {
    let transport = gd_macos_client::UnixTransport::connect(socket).map_err(|error| {
        let detail = sanitize_helper_detail(&platform_error_message(&error), token);
        VoiceError::unavailable(
            "helper_unavailable",
            format!("helper connection failed at {}: {detail}", socket.display()),
        )
    })?;
    let client = match token {
        Some(token) => gd_macos_client::MacosHelperClient::new(transport).with_auth(token),
        None => gd_macos_client::MacosHelperClient::new(transport),
    };
    let config_path = options.config_path.as_ref().ok_or_else(|| {
        VoiceError::unavailable(
            "provider_not_configured",
            "provider config directory is unavailable (HOME is not set)",
        )
    })?;
    let selection = resolve_stt_provider(config_path, &options.env)?;
    let stt = build_openai_stt(&selection, validated.language.as_deref())?;
    let pipeline = build_pipeline(stt, validated.mode)?;
    let runner = build_runner(client, pipeline, validated)?;
    Ok(Box::new(runner))
}

#[cfg(unix)]
fn platform_error_message(error: &gd_macos_client::PlatformError) -> String {
    match error {
        gd_macos_client::PlatformError::Io(message) => format!("helper io: {message}"),
        gd_macos_client::PlatformError::Protocol(message) => format!("helper protocol: {message}"),
        gd_macos_client::PlatformError::Auth(_) => "helper authentication failed".into(),
        gd_macos_client::PlatformError::Timeout => "helper request timed out".into(),
    }
}

/// Convenience constructor for tests and service wiring.
pub fn boxed_options(
    auth: SharedHelperAuth,
    config_path: Option<PathBuf>,
    env: EnvLookup,
    default_socket: Option<PathBuf>,
    env_token: Option<String>,
) -> ProductionOptions {
    ProductionOptions {
        auth,
        config_path,
        env,
        default_socket,
        env_token,
        probe_timeout: HELPER_PROBE_TIMEOUT,
    }
}
