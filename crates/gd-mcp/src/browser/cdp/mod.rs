//! Loopback-only CDP client for browser control (scope G-01/OS-21).
pub mod client;
pub mod discovery;
pub mod http_get;
mod http_parse;
pub mod lease;
pub mod loopback;
pub mod session;
pub mod transport;

pub use client::{CdpClient, MAX_CDP_FRAME_BYTES};
pub use discovery::{CdpTarget, DevtoolsEndpoint, DEFAULT_DEVTOOLS_ENDPOINT};
pub use http_get::CdpTimeouts;
pub use http_parse::MAX_DISCOVERY_BYTES;
pub use lease::{LeaseManager, TabLease, DEFAULT_LEASE_TTL};
pub use loopback::{parse_loopback_endpoint, validate_devtools_ws_url, LoopbackEndpoint};
pub use session::CdpSession;
pub use transport::{CdpTransport, WsCdpTransport};
