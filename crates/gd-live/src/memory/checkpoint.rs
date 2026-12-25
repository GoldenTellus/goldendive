//! Durable checkpoint/resume state stored in the VFS `files` table per scope.

use serde_json::{json, Value};

use super::error::MemoryError;
use super::schema;
use super::store::SqliteMemoryStore;
use super::types::{CheckpointState, CHECKPOINT_VERSION, CHECKPOINT_VFS_PATH, MAX_SCOPE_KEY_CHARS};

fn normalize_scope(scope: &str) -> String {
    let trimmed = scope.trim();
    if trimmed.is_empty() {
        String::new()
    } else if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    }
}

fn checkpoint_path(scope: &str) -> String {
    format!("{}{CHECKPOINT_VFS_PATH}", normalize_scope(scope))
}

impl SqliteMemoryStore {
    /// Save the latest completed `step_id` as the resume checkpoint for `scope`.
    /// The payload is stored at `<scope>vfs/.checkpoint.json` in the `files`
    /// table, so scope purge/clear and TTL expiry also remove it.
    pub fn set_checkpoint(&self, scope: &str, step_id: i64) -> Result<(), MemoryError> {
        let normalized = normalize_scope(scope);
        let mut state = self
            .checkpoint(scope)?
            .unwrap_or_else(|| CheckpointState::new(normalized.clone(), step_id));
        state.scope = normalized;
        state.step_id = step_id;
        state.updated_at = schema::now_secs();
        self.set_checkpoint_state(&state)
    }

    /// Persist richer checkpoint state (step/logical step/redacted primary goal).
    pub fn set_checkpoint_state(&self, state: &CheckpointState) -> Result<(), MemoryError> {
        let scope = normalize_scope(&state.scope);
        Self::check_len("scope_key", &scope, MAX_SCOPE_KEY_CHARS)?;
        if state.step_id < 0 || state.logical_step < 0 {
            return Err(MemoryError::InvalidField(
                "checkpoint step ids must be non-negative",
            ));
        }
        let goal = state.primary_goal.as_deref().map(|text| self.redact(text));
        let updated_at = if state.updated_at > 0.0 {
            state.updated_at
        } else {
            schema::now_secs()
        };
        let payload = json!({
            "version": CHECKPOINT_VERSION,
            "scope": scope,
            "step_id": state.step_id,
            "logical_step": state.logical_step,
            "primary_goal": goal,
            "updated_at": updated_at,
        })
        .to_string();
        self.write_file(&checkpoint_path(&scope), &payload, false)?;
        Ok(())
    }

    /// Load the checkpoint state for `scope` (`None` when absent or expired).
    pub fn checkpoint(&self, scope: &str) -> Result<Option<CheckpointState>, MemoryError> {
        let normalized = normalize_scope(scope);
        let Some(file) = self.read_file(&checkpoint_path(&normalized))? else {
            return Ok(None);
        };
        let state = parse_checkpoint(&normalized, &file.content)?;
        if self.budget.ttl_enabled() {
            let freshness = if state.updated_at > 0.0 {
                state.updated_at
            } else {
                file.updated_at
            };
            let now = schema::now_secs();
            if freshness > 0.0 && now - freshness > self.budget.ttl_seconds() as f64 {
                return Ok(None);
            }
        }
        Ok(Some(state))
    }

    /// Convenience accessor for just the checkpoint `step_id`.
    pub fn checkpoint_step(&self, scope: &str) -> Result<Option<i64>, MemoryError> {
        Ok(self.checkpoint(scope)?.map(|state| state.step_id))
    }
}

fn parse_checkpoint(scope: &str, raw: &str) -> Result<CheckpointState, MemoryError> {
    let value: Value =
        serde_json::from_str(raw).map_err(|err| MemoryError::InvalidCheckpoint(err.to_string()))?;
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version != u64::from(CHECKPOINT_VERSION) {
        return Err(MemoryError::InvalidCheckpoint(format!(
            "unsupported checkpoint version {version}"
        )));
    }
    let step_id = value
        .get("step_id")
        .and_then(Value::as_i64)
        .ok_or_else(|| MemoryError::InvalidCheckpoint("missing step_id".into()))?;
    Ok(CheckpointState {
        scope: scope.to_string(),
        step_id,
        logical_step: value
            .get("logical_step")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        primary_goal: value
            .get("primary_goal")
            .and_then(Value::as_str)
            .map(str::to_string),
        updated_at: value
            .get("updated_at")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
    })
}
