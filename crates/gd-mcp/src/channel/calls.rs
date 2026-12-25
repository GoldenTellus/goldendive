//! Channel tool call forwarding, bounded queueing and backend error mapping.
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::channel::backend::{sanitize_backend_message, BackendCall, BackendError};
use crate::channel::events::emit_locked;
use crate::channel::hub::ChannelHub;
use crate::channel::protocol::{validate_call_request, CallRequest};
use crate::channel::state::PendingCall;
use crate::channel::status::{ChannelEventKind, DelegateOutcome};
use crate::channel::types::{ChannelError, CHANNEL_PROTOCOL};

#[derive(Debug, Clone, PartialEq)]
pub enum CallResult {
    Completed {
        call_id: String,
        channel_id: String,
        result: Value,
        elapsed_ms: u64,
    },
    Queued {
        call_id: String,
        channel_id: String,
        queue_len: usize,
    },
}

impl CallResult {
    pub fn status(&self) -> u16 {
        match self {
            Self::Completed { .. } => 200,
            Self::Queued { .. } => 202,
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Completed {
                call_id,
                channel_id,
                result,
                elapsed_ms,
            } => json!({
                "protocol": CHANNEL_PROTOCOL,
                "status": "done",
                "call_id": call_id,
                "channel_id": channel_id,
                "result": result,
                "elapsed_ms": elapsed_ms,
            }),
            Self::Queued {
                call_id,
                channel_id,
                queue_len,
            } => json!({
                "protocol": CHANNEL_PROTOCOL,
                "status": "queued",
                "call_id": call_id,
                "channel_id": channel_id,
                "queue_len": queue_len,
            }),
        }
    }
}

impl ChannelHub {
    pub fn call(&self, request: CallRequest) -> Result<CallResult, ChannelError> {
        validate_call_request(&request, &self.config)?;
        let now = self.clock.now();
        let timeout = request
            .timeout_ms
            .map(Duration::from_millis)
            .unwrap_or(self.config.call_timeout)
            .min(self.config.max_call_timeout);
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        let channel_id = self.resolve_call_target_locked(&reg, &request)?;
        if self.backend.is_none() {
            let full = reg
                .channels
                .get(&channel_id)
                .is_some_and(|entry| entry.pending.len() >= self.config.max_pending_calls);
            if full {
                return Err(ChannelError::new(
                    429,
                    "channel_queue_full",
                    "pending channel call queue is full",
                ));
            }
            let call_id = reg.next_call_id();
            let queue_len;
            {
                let entry = reg.channels.get_mut(&channel_id).expect("resolved above");
                entry.pending.push_back(PendingCall {
                    call_id: call_id.clone(),
                    channel_id: channel_id.clone(),
                    name: request.name.clone(),
                    arguments: request.arguments.clone(),
                    timeout,
                    run_id: request.run_id.clone(),
                    enqueued_at: now,
                });
                queue_len = entry.pending.len();
                entry.last_activity = now;
            }
            emit_locked(
                &mut reg,
                &channel_id,
                ChannelEventKind::Call,
                json!({"call_id": call_id, "tool": request.name, "status": "queued"}),
            )?;
            return Ok(CallResult::Queued {
                call_id,
                channel_id,
                queue_len,
            });
        }
        let call_id = reg.next_call_id();
        {
            let entry = reg.channels.get_mut(&channel_id).expect("resolved above");
            entry.last_activity = now;
        }
        emit_locked(
            &mut reg,
            &channel_id,
            ChannelEventKind::Call,
            json!({"call_id": call_id, "tool": request.name, "status": "started"}),
        )?;
        drop(reg);
        self.invoke_backend(channel_id, call_id, request, timeout)
    }

    fn invoke_backend(
        &self,
        channel_id: String,
        call_id: String,
        request: CallRequest,
        timeout: Duration,
    ) -> Result<CallResult, ChannelError> {
        let backend = self.backend.clone().ok_or_else(|| {
            ChannelError::unavailable("channel_backend_unavailable", "no backend")
        })?;
        let call = BackendCall {
            call_id: call_id.clone(),
            channel_id: channel_id.clone(),
            tool: request.name.clone(),
            arguments: request.arguments,
            run_id: request.run_id,
            timeout,
        };
        let started = Instant::now();
        let (tx, rx) = mpsc::sync_channel(1);
        let call_for_thread = call.clone();
        std::thread::Builder::new()
            .name("gd-channel-call".into())
            .spawn(move || {
                let _ = tx.send(backend.invoke(&call_for_thread));
            })
            .map_err(|_| ChannelError::new(500, "internal_error", "cannot spawn channel call"))?;
        let outcome = match rx.recv_timeout(timeout) {
            Ok(outcome) => outcome,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(BackendError::Timeout),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(BackendError::Failed(
                "channel backend worker stopped unexpectedly".into(),
            )),
        };
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let now = self.clock.now();
        match outcome {
            Ok(result) => {
                if serde_json::to_string(&result)
                    .map(|s| s.len())
                    .unwrap_or(usize::MAX)
                    > self.config.max_result_bytes
                {
                    let error = ChannelError::new(
                        502,
                        "channel_result_too_large",
                        "channel backend result exceeds the size limit",
                    );
                    self.finish_call_event(&channel_id, &call_id, "failed", elapsed_ms, now);
                    return Err(error);
                }
                self.finish_call_event(&channel_id, &call_id, "done", elapsed_ms, now);
                Ok(CallResult::Completed {
                    call_id,
                    channel_id,
                    result,
                    elapsed_ms,
                })
            }
            Err(error) => {
                let mapped = map_backend_error(error);
                let status = if mapped.status == 504 {
                    "timeout"
                } else {
                    "failed"
                };
                self.finish_call_event(&channel_id, &call_id, status, elapsed_ms, now);
                Err(mapped)
            }
        }
    }

    fn finish_call_event(
        &self,
        channel_id: &str,
        call_id: &str,
        status: &str,
        elapsed_ms: u64,
        now: Instant,
    ) {
        if let Ok(mut reg) = self.lock() {
            if let Some(entry) = reg.channels.get_mut(channel_id) {
                entry.last_activity = now;
            }
            let _ = emit_locked(
                &mut reg,
                channel_id,
                ChannelEventKind::Call,
                json!({"call_id": call_id, "status": status, "elapsed_ms": elapsed_ms}),
            );
        }
    }

    /// Claim the oldest queued call for a channel (validated by handle).
    pub fn take_pending(
        &self,
        channel_id: &str,
        handle: &str,
    ) -> Result<Option<PendingCall>, ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        self.verify_handle_locked(&reg, channel_id, handle)?;
        let entry = reg.channels.get_mut(channel_id).expect("verified above");
        Ok(entry.pending.pop_front())
    }
}

pub(crate) fn map_backend_error(error: BackendError) -> ChannelError {
    match error {
        BackendError::Unavailable(message) => ChannelError::unavailable(
            "channel_backend_unavailable",
            sanitize_backend_message(&message),
        ),
        BackendError::Rejected { code, message } => {
            ChannelError::new(502, code, sanitize_backend_message(&message))
        }
        BackendError::Timeout => ChannelError::new(
            504,
            "channel_call_timeout",
            "channel backend call timed out",
        ),
        BackendError::Failed(message) => ChannelError::new(
            502,
            "channel_backend_error",
            sanitize_backend_message(&message),
        ),
        BackendError::NotConfigured => ChannelError::unavailable(
            "channel_backend_unavailable",
            "channel backend is not configured",
        ),
    }
}

/// Convert a delegate outcome into an event payload (used by delegate wiring).
pub fn outcome_event(outcome: &DelegateOutcome) -> Value {
    json!({
        "protocol": CHANNEL_PROTOCOL,
        "event": "delegate",
        "run_id": outcome.run_id,
        "verdict": outcome.verdict.as_str(),
        "ok": outcome.ok,
        "code": outcome.code,
    })
}
