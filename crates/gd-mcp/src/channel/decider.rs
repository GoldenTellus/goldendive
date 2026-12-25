//! Delegate decider boundary: selects Claude Code/Antigravity channels.
use crate::channel::delegate::DelegateRun;
use crate::channel::hub::ChannelHub;
use crate::channel::resident::decider_channel_type;
use crate::channel::status::ChannelStatus;
use crate::channel::types::{ChannelError, ChannelType};

/// Decider boundary for built-in channels: selects an attached channel of the
/// requested type and creates delegate runs. Only Claude Code and Antigravity
/// are accepted; OpenCode/Codex stay external MCP clients.
#[derive(Debug, Clone)]
pub struct DelegateDecider {
    hub: ChannelHub,
}

impl DelegateDecider {
    pub fn new(hub: ChannelHub) -> Self {
        Self { hub }
    }

    pub fn hub(&self) -> &ChannelHub {
        &self.hub
    }

    pub fn parse_decider(name: &str) -> Result<ChannelType, ChannelError> {
        decider_channel_type(name)
    }

    pub fn status(&self, decider: &str) -> Result<ChannelStatus, ChannelError> {
        let channel_type = decider_channel_type(decider)?;
        let channel_id = self
            .hub
            .newest_channel_of_type(channel_type)
            .ok_or_else(|| {
                ChannelError::unavailable(
                    "channel_unavailable",
                    format!("no {} channel is attached", channel_type.as_str()),
                )
            })?;
        self.hub.status(&channel_id)
    }

    /// Create a run against the newest attached channel for `decider`.
    pub fn start_run(
        &self,
        decider: &str,
        run_id: &str,
        thread_id: Option<String>,
    ) -> Result<DelegateRun, ChannelError> {
        let channel_type = decider_channel_type(decider)?;
        let channel_id = self
            .hub
            .newest_channel_of_type(channel_type)
            .ok_or_else(|| {
                ChannelError::unavailable(
                    "channel_unavailable",
                    format!("no {} channel is attached", channel_type.as_str()),
                )
            })?;
        Ok(DelegateRun::new(
            run_id,
            channel_id,
            thread_id,
            self.hub.config(),
            self.hub.now(),
        ))
    }
}
