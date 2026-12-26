//! Local voice model management routes for `/voice/models/*`.
//!
//! [`ModelRegistry`] provides the real in-memory lifecycle state machine
//! (not_installed/installing/installed/loading/loaded/failed, SHA and permission
//! errors). Actual downloads/runtime hosting are host concerns that are not
//! wired here: install/load fail closed with structured 503s instead of
//! pretending a model was downloaded or loaded.

use gd_stt::{ModelError, ModelKind, ModelRegistry, ModelState};
use serde_json::{json, Value};

use crate::control_plane::ControlError;

pub const VOICE_MODELS_PATH: &str = "/voice/models";
pub const VOICE_MODELS_INSTALL_PATH: &str = "/voice/models/install";
pub const VOICE_MODELS_CANCEL_PATH: &str = "/voice/models/cancel";
pub const VOICE_MODELS_DELETE_PATH: &str = "/voice/models/delete";
pub const VOICE_MODELS_LOAD_PATH: &str = "/voice/models/load";

pub const MODEL_DOWNLOADER_NOTE: &str =
    "Local model lifecycle state is real, but the runtime downloader/host loader is not wired in this build; install/load return structured 503 errors instead of pretending to download or load.";

/// Known local STT model ids from the 1.0 scope. None are preinstalled.
pub fn default_registry() -> ModelRegistry {
    let mut registry = ModelRegistry::new();
    registry.register("sensevoice", ModelKind::Stt);
    registry.register("qwen3-asr", ModelKind::Stt);
    registry.register("whisper", ModelKind::Stt);
    registry
}

fn kind_name(kind: ModelKind) -> &'static str {
    match kind {
        ModelKind::Stt => "stt",
        ModelKind::Tts => "tts",
    }
}

pub fn snapshot_json(registry: &ModelRegistry) -> Value {
    let models: Vec<Value> = registry
        .list()
        .iter()
        .map(|model| {
            let state = registry
                .state(&model.id)
                .unwrap_or(ModelState::NotInstalled);
            json!({
                "id": model.id,
                "kind": kind_name(model.kind),
                "state": state.id(),
                "installed": model.installed,
                "loaded": model.loaded,
                "active": registry.active(model.kind) == Some(model.id.as_str()),
                "lastError": registry.last_error(&model.id),
            })
        })
        .collect();
    json!({
        "models": models,
        "count": models.len(),
        "active": {
            "stt": registry.active(ModelKind::Stt),
            "tts": registry.active(ModelKind::Tts),
        },
        "downloaderReady": false,
        "runtimeReady": false,
        "note": MODEL_DOWNLOADER_NOTE,
    })
}

pub fn model_error_to_control(error: ModelError) -> ControlError {
    match error {
        ModelError::NotFound(id) => {
            ControlError::new(404, "model_not_found", format!("model {id} was not found"))
        }
        ModelError::NotInstalled(id) => ControlError::new(
            409,
            "model_not_installed",
            format!("model {id} is not installed"),
        ),
        ModelError::NotInstalling(id) => ControlError::new(
            409,
            "model_not_installing",
            format!("model {id} is not installing"),
        ),
        ModelError::NotLoading(id) => ControlError::new(
            409,
            "model_not_loading",
            format!("model {id} is not loading"),
        ),
        ModelError::Busy(id) => ControlError::new(
            409,
            "model_busy",
            format!("model {id} already has an operation in progress"),
        ),
        ModelError::PermissionDenied { id, capability } => ControlError::new(
            503,
            "model_permission_denied",
            format!("permission denied for {capability} on model {id}"),
        ),
        ModelError::ShaMismatch { id, .. } => ControlError::new(
            409,
            "model_sha_mismatch",
            format!("model {id} failed SHA-256 verification"),
        ),
        ModelError::LoadFailed { id, .. } => ControlError::new(
            500,
            "model_load_failed",
            format!("model {id} failed to load"),
        ),
    }
}

pub fn model_runtime_unavailable() -> ControlError {
    ControlError::new(
        503,
        "model_runtime_unavailable",
        "local model runtime host is not wired in this build",
    )
}

pub fn model_downloader_unavailable() -> ControlError {
    ControlError::new(
        503,
        "model_downloader_unavailable",
        "local model downloader is not wired in this build",
    )
}
