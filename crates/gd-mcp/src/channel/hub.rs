//! Thread-safe channel hub: shared state, attach/stream attach and construction.
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use crate::channel::backend::ChannelBackend;
use crate::channel::protocol::AttachRequest;
use crate::channel::state::{ChannelEntry, ChannelIdentity, Registry};
use crate::channel::subscriptions::ChannelSubscription;
use crate::channel::types::{AttachedChannel, ChannelConfig, ChannelError};
use crate::clock::{Clock, SystemClock};

#[derive(Clone)]
pub struct ChannelHub {
    pub(crate) config: ChannelConfig,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) backend: Option<Arc<dyn ChannelBackend>>,
    pub(crate) registry: Arc<Mutex<Registry>>,
}

impl std::fmt::Debug for ChannelHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelHub")
            .field("config", &self.config)
            .field("backend_mode", &self.backend_mode())
            .finish_non_exhaustive()
    }
}

impl Default for ChannelHub {
    fn default() -> Self {
        Self::new(ChannelConfig::default())
    }
}

impl ChannelHub {
    pub fn new(config: ChannelConfig) -> Self {
        Self {
            config,
            clock: Arc::new(SystemClock),
            backend: None,
            registry: Arc::new(Mutex::new(Registry::default())),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    pub fn with_backend(mut self, backend: Arc<dyn ChannelBackend>) -> Self {
        self.backend = Some(backend);
        self
    }

    pub fn config(&self) -> &ChannelConfig {
        &self.config
    }

    pub(crate) fn now(&self) -> std::time::Instant {
        self.clock.now()
    }

    pub fn backend_mode(&self) -> &'static str {
        if self.backend.is_some() {
            "wired"
        } else {
            "queue"
        }
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Registry>, ChannelError> {
        self.registry
            .lock()
            .map_err(|_| ChannelError::new(500, "internal_error", "channel state lock is poisoned"))
    }

    /// Attach a new channel via JSON (no SSE listener yet).
    pub fn attach(&self, request: AttachRequest) -> Result<AttachedChannel, ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        self.attach_locked(&mut reg, request, now, false)
    }

    /// Attach a new channel and open its SSE listener; the first event is
    /// `attached` carrying the opaque handle.
    pub fn attach_stream(
        &self,
        request: AttachRequest,
    ) -> Result<(ChannelSubscription, AttachedChannel), ChannelError> {
        let now = self.clock.now();
        let mut reg = self.lock()?;
        self.expire_locked(&mut reg, now);
        let attached = self.attach_locked(&mut reg, request, now, true)?;
        let channel_id = attached.status.channel_id.clone();
        let subscription = match self.subscribe_locked(&mut reg, &channel_id, None) {
            Ok(subscription) => subscription,
            Err(error) => {
                reg.remove(&channel_id);
                return Err(error);
            }
        };
        crate::channel::events::emit_attached_locked(
            &mut reg,
            &channel_id,
            &attached.handle,
            &attached.status,
        )?;
        Ok((subscription, attached))
    }

    pub(crate) fn attach_locked(
        &self,
        reg: &mut Registry,
        request: AttachRequest,
        now: Instant,
        sse_attached: bool,
    ) -> Result<AttachedChannel, ChannelError> {
        if reg.channels.len() >= self.config.max_channels {
            return Err(ChannelError::unavailable(
                "channel_limit_reached",
                "too many channels are attached",
            ));
        }
        let channel_id = reg.next_channel_id();
        let handle = Registry::generate_handle();
        let client = request
            .client
            .unwrap_or_else(|| request.channel_type.as_str().to_string());
        let bridge_id = request
            .bridge_id
            .unwrap_or_else(|| format!("attach-{channel_id}"));
        let entry = ChannelEntry::new(
            ChannelIdentity {
                id: channel_id.clone(),
                handle: handle.clone(),
                channel_type: request.channel_type,
                client,
                bridge_id,
                model: request.model,
            },
            now,
            sse_attached,
            self.config.max_event_log,
        );
        let status = self.status_of(&entry, now);
        reg.insert(entry);
        Ok(AttachedChannel { handle, status })
    }
}
