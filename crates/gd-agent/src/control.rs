//! Shared session run controls: abort/continue, steering and cancellation tokens.

use std::sync::{Arc, Mutex};

use gd_model::CancelToken;

use crate::thread::{LoopControl, RunControl, SteerInbox};

#[derive(Debug)]
struct Shared {
    control: RunControl,
    steer: SteerInbox,
    model_cancel: CancelToken,
    core_cancel: Option<Arc<gd_core::CancelToken>>,
}

/// Cloneable handle to abort, continue, steer or cancel a running session.
#[derive(Debug, Clone)]
pub struct SessionHandle {
    shared: Arc<Mutex<Shared>>,
}

impl Default for SessionHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionHandle {
    pub fn new() -> Self {
        Self::new_with(crate::thread::DEFAULT_EMPTY_NUDGES)
    }

    pub fn new_with(max_empty_nudges: u8) -> Self {
        Self {
            shared: Arc::new(Mutex::new(Shared {
                control: RunControl::new(max_empty_nudges),
                steer: SteerInbox::default(),
                model_cancel: CancelToken::new(),
                core_cancel: None,
            })),
        }
    }

    /// Abort the active run and cancel any in-flight model stream/engine step.
    pub fn request_abort(&self) {
        let mut shared = self.shared.lock().expect("session control lock");
        shared.control.request_abort();
        shared.model_cancel.cancel();
        if let Some(token) = &shared.core_cancel {
            token.cancel("aborted");
        }
    }

    /// Resume after a pause/abort; clears the abort flag and prepares fresh cancel tokens.
    pub fn request_continue(&self) -> LoopControl {
        let mut shared = self.shared.lock().expect("session control lock");
        shared.core_cancel = None;
        shared.model_cancel = CancelToken::new();
        shared.control.request_continue()
    }

    pub fn check(&self) -> LoopControl {
        self.shared
            .lock()
            .expect("session control lock")
            .control
            .check()
    }

    pub fn is_aborted(&self) -> bool {
        self.check() == LoopControl::Aborted
    }

    pub fn push_steer(&self, text: impl Into<String>) {
        self.shared
            .lock()
            .expect("session control lock")
            .steer
            .push(text);
    }

    pub fn pop_steer(&self) -> Option<String> {
        self.shared
            .lock()
            .expect("session control lock")
            .steer
            .pop()
    }

    pub fn steer_len(&self) -> usize {
        self.shared
            .lock()
            .expect("session control lock")
            .steer
            .len()
    }

    pub fn after_assistant(&self, text: &str) -> Option<String> {
        self.shared
            .lock()
            .expect("session control lock")
            .control
            .after_assistant(text)
    }

    /// Cancel only the active model request (used for planner timeouts).
    pub fn cancel_planner(&self) {
        self.shared
            .lock()
            .expect("session control lock")
            .model_cancel
            .cancel();
    }

    pub fn model_cancel(&self) -> CancelToken {
        self.shared
            .lock()
            .expect("session control lock")
            .model_cancel
            .clone()
    }

    pub fn set_core_cancel(&self, token: Arc<gd_core::CancelToken>) {
        self.shared
            .lock()
            .expect("session control lock")
            .core_cancel = Some(token);
    }

    pub fn clear_core_cancel(&self) {
        self.shared
            .lock()
            .expect("session control lock")
            .core_cancel = None;
    }
}
