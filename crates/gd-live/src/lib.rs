//! Realtime voice / Skydive runtime contracts: state machine, reconnect, memory and replay.
#![forbid(unsafe_code)]

pub mod adapter;
pub mod memory;
pub mod reconnect;
pub mod replay;
pub mod replay_store;
pub mod state;

pub use adapter::{AdapterSpec, FakeLiveAdapter, LiveFrame};
pub use memory::{MemoryBudget, MemoryStore, TurnRecord, TABLES};
pub use reconnect::{next_backoff_ms, ReconnectPolicy};
pub use replay::{ReplayConfig, ReplayRecorder};
pub use replay_store::{ReplayStore, MAX_EPISODE_ID_LEN};
pub use state::{LivePhase, LiveSessionState};
