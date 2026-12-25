//! Realtime voice provider adapters: protocol codecs and the WebSocket session driver.

pub mod codec;
pub mod event;
pub mod session;

pub use codec::{
    base64_decode, base64_encode, codec_for, ProtocolError, ProviderCodec, RealtimeCodec,
    DEFAULT_MAX_AUDIO_CHUNK_BYTES,
};
pub use event::{
    InterruptReason, LiveError, LiveStopReason, RealtimeClientEvent, RealtimeCommand,
    RealtimeEndpoint, RealtimeEvent, RealtimeProvider, RealtimeSessionConfig, RealtimeTool,
    TurnDetection,
};
pub use session::{
    RealtimeConfig, RealtimeConnection, RealtimeSession, RealtimeTiming, SystemTiming,
    DEFAULT_CONNECT_TIMEOUT_MS, DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_UTTERANCE_BYTES,
    DEFAULT_SAMPLE_RATE_HZ, DEFAULT_WRITE_TIMEOUT_MS,
};
