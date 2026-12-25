//! Realtime voice / Skydive runtime contracts: state machine, reconnect, memory,
//! replay, provider WebSocket adapters, streaming voice composition and agent bridge.
#![forbid(unsafe_code)]

pub mod adapter;
pub mod agent_bridge;
pub mod memory;
pub mod realtime;
pub mod reconnect;
pub mod replay;
pub mod replay_store;
pub mod runner;
pub mod state;
pub mod voice;

pub use adapter::{AdapterSpec, FakeLiveAdapter, LiveFrame};
pub use agent_bridge::{
    dispatch_voice_turn, RoutedVoiceTurn, TranscriptSource, VecEventSink, VoiceAgentEvent,
    VoiceAgentOutcome, VoiceEventSink, VoiceTurn, VoiceTurnRouter, DEFAULT_MAX_VOICE_TURN_CHARS,
};
pub use memory::{
    BlobDims, BlobRecord, CheckpointState, FileRecord, GcReport, HistoryItemRecord, MemoryBudget,
    MemoryCipher, MemoryError, MemoryRedactor, MemoryStats, MemoryStore, NoopCipher, PurgeReport,
    SqliteMemoryStore, TableStats, TaskRecord, TurnRecord, CHECKPOINT_VFS_PATH, DEFAULT_MAX_BYTES,
    DEFAULT_TTL_DAYS, MAX_BLOB_BYTES, REDACTION_MARK, TABLES,
};
pub use realtime::{
    base64_decode, base64_encode, codec_for, InterruptReason, LiveError, LiveStopReason,
    ProtocolError, ProviderCodec, RealtimeClientEvent, RealtimeCodec, RealtimeCommand,
    RealtimeConfig, RealtimeConnection, RealtimeEndpoint, RealtimeEvent, RealtimeProvider,
    RealtimeSession, RealtimeSessionConfig, RealtimeTiming, RealtimeTool, SystemTiming,
    TurnDetection,
};
pub use reconnect::{next_backoff_ms, ReconnectPolicy};
pub use replay::{ReplayConfig, ReplayRecorder};
pub use replay_store::{ReplayStore, MAX_EPISODE_ID_LEN};
pub use runner::{
    VoiceRunner, VoiceRunnerConfig, VoiceRunnerError, VoiceRunnerEvent, VoiceRunnerState,
};
pub use state::{LivePhase, LiveSessionState};
pub use voice::{VoiceBridge, VoiceBridgeConfig, VoiceBridgeEvent};
