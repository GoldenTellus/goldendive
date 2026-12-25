//! Shared helpers for gd-mcp channel integration tests.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use gd_mcp::channel::backend::{BackendCall, BackendError, ChannelBackend};
use gd_mcp::channel::protocol::AttachRequest;
use gd_mcp::channel::{ChannelConfig, ChannelHub, ChannelType};
use gd_mcp::clock::ManualClock;
use serde_json::Value;

pub fn config() -> ChannelConfig {
    ChannelConfig {
        idle_timeout: Duration::from_secs(180),
        stdio_timeout: Duration::from_secs(900),
        standby_timeout: Duration::from_secs(150),
        resident_timeout: Duration::from_secs(900),
        call_timeout: Duration::from_secs(2),
        max_call_timeout: Duration::from_secs(60),
        max_channels: 8,
        max_pending_calls: 2,
        max_streams_per_channel: 2,
        max_event_log: 16,
        max_tool_args_bytes: 128,
        max_result_bytes: 1024,
    }
}

pub fn hub_and_clock(config: ChannelConfig) -> (ChannelHub, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new());
    let hub = ChannelHub::new(config).with_clock(clock.clone());
    (hub, clock)
}

pub fn attach_req(ty: ChannelType) -> AttachRequest {
    AttachRequest {
        channel_type: ty,
        client: Some("test-client".into()),
        bridge_id: Some("bridge-1".into()),
        model: Some("sonnet".into()),
    }
}

pub fn attach_with_handle(hub: &ChannelHub) -> (String, String) {
    let attached = hub.attach(attach_req(ChannelType::ClaudeCode)).unwrap();
    (attached.status.channel_id, attached.handle)
}

pub struct FakeBackend {
    pub seen: Mutex<Vec<BackendCall>>,
    pub result: Result<Value, BackendError>,
    pub delay: Duration,
}

impl ChannelBackend for FakeBackend {
    fn invoke(&self, call: &BackendCall) -> Result<Value, BackendError> {
        self.seen.lock().unwrap().push(call.clone());
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        self.result.clone()
    }
}

pub fn backend_hub(
    cfg: ChannelConfig,
    result: Result<Value, BackendError>,
    delay: Duration,
) -> (ChannelHub, Arc<FakeBackend>) {
    let backend = Arc::new(FakeBackend {
        seen: Mutex::new(Vec::new()),
        result,
        delay,
    });
    let clock = Arc::new(ManualClock::new());
    let hub = ChannelHub::new(cfg)
        .with_clock(clock)
        .with_backend(backend.clone());
    (hub, backend)
}
