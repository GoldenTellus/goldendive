//! Bridge from finalized voice turns to the in-process session task service.
//!
//! Spoken transcripts are untrusted input: every turn goes through
//! `SessionService::submit_task` (ControlPlane validation, planner allowlist,
//! SafetyGate). Only `dry-run` (default) and explicitly selected `background`
//! are accepted; `drive` is rejected because voice has no consent UI. No
//! transcript text is logged or returned in errors: results carry task views
//! or structured per-turn errors.

use serde::{Deserialize, Serialize};

use crate::session::{SessionService, SessionTaskView, SubmitTaskRequest};
use crate::voice::error::VoiceError;
use crate::voice::service::VoiceService;
use crate::voice::types::MAX_DISPATCH_TURNS;

const MAX_APPS: usize = 8;
const MAX_APP_CHARS: usize = 256;

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDispatchRequest {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub apps: Option<Vec<String>>,
    #[serde(default)]
    pub turn_ids: Option<Vec<u64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDispatchTurnView {
    pub utterance_id: u64,
    pub source: String,
    pub at_ms: u64,
    pub task: Option<SessionTaskView>,
    pub error: Option<VoiceError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDispatchView {
    pub mode: String,
    pub turns: Vec<VoiceDispatchTurnView>,
}

fn resolve_mode(raw: Option<&str>) -> Result<&'static str, VoiceError> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None | Some("dry-run") => Ok("dry-run"),
        Some("background") => Ok("background"),
        Some("drive") => Err(VoiceError::new(
            400,
            "drive_not_supported",
            "voice dispatch supports dry-run and background only; drive requires explicit consent in the Session panel",
        )),
        Some(_) => Err(VoiceError::invalid_args(
            "mode must be 'dry-run' or 'background'",
        )),
    }
}

fn validate_apps(apps: Option<&[String]>) -> Result<Option<Vec<String>>, VoiceError> {
    let Some(items) = apps else {
        return Ok(None);
    };
    if items.is_empty() || items.len() > MAX_APPS {
        return Err(VoiceError::invalid_args(format!(
            "apps must contain 1-{MAX_APPS} app names"
        )));
    }
    let mut normalized: Vec<String> = Vec::with_capacity(items.len());
    for (index, app) in items.iter().enumerate() {
        let trimmed = app.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            return Err(VoiceError::invalid_args(format!(
                "apps[{index}] must be a non-empty name without control characters"
            )));
        }
        if trimmed.chars().count() > MAX_APP_CHARS {
            return Err(VoiceError::invalid_args(format!(
                "apps[{index}] name exceeds {MAX_APP_CHARS} characters"
            )));
        }
        if normalized
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(trimmed))
        {
            return Err(VoiceError::invalid_args(format!(
                "apps[{index}] is a duplicate app"
            )));
        }
        normalized.push(trimmed.to_string());
    }
    Ok(Some(normalized))
}

fn validate_turn_ids(turn_ids: Option<&[u64]>) -> Result<Option<Vec<u64>>, VoiceError> {
    let Some(ids) = turn_ids else {
        return Ok(None);
    };
    if ids.is_empty() {
        return Err(VoiceError::invalid_args("turnIds must not be empty"));
    }
    if ids.len() > MAX_DISPATCH_TURNS {
        return Err(VoiceError::invalid_args(format!(
            "turnIds exceeds {MAX_DISPATCH_TURNS} turns"
        )));
    }
    let mut unique: Vec<u64> = Vec::with_capacity(ids.len());
    for id in ids {
        if unique.contains(id) {
            return Err(VoiceError::invalid_args(format!(
                "turnIds contains duplicate turn {id}"
            )));
        }
        unique.push(*id);
    }
    Ok(Some(unique))
}

/// Validate request fields, then dispatch selected pending turns in order.
/// Modes are limited to dry-run/background; per-turn session errors (e.g.
/// 409 `run_in_progress`, 503 `planner_unavailable`) are surfaced and the turn
/// stays archived so it can be retried.
pub fn dispatch_turns(
    voice: &VoiceService,
    session: &SessionService,
    request: VoiceDispatchRequest,
) -> Result<VoiceDispatchView, VoiceError> {
    let mode = resolve_mode(request.mode.as_deref())?;
    let apps = validate_apps(request.apps.as_deref())?;
    let turn_ids = validate_turn_ids(request.turn_ids.as_deref())?;
    let selected = voice.take_turns_for_dispatch(turn_ids.as_deref(), MAX_DISPATCH_TURNS)?;
    let mut turns = Vec::with_capacity(selected.len());
    for turn in selected {
        let utterance_id = turn.view.utterance_id;
        let submit = SubmitTaskRequest {
            instruction: turn.view.text.trim().to_string(),
            apps: apps.clone(),
            mode: Some(mode.to_string()),
            ..SubmitTaskRequest::default()
        };
        let (task, error) = match session.submit_task(submit) {
            Ok(task) => {
                voice.confirm_turn_dispatched(utterance_id);
                (Some(task), None)
            }
            Err(error) => {
                let sanitized = VoiceError::new(error.status, error.code, error.message)
                    .sanitized(&voice.redactor());
                (None, Some(sanitized))
            }
        };
        turns.push(VoiceDispatchTurnView {
            utterance_id,
            source: turn.view.source.clone(),
            at_ms: turn.view.at_ms,
            task,
            error,
        });
    }
    Ok(VoiceDispatchView {
        mode: mode.to_string(),
        turns,
    })
}
