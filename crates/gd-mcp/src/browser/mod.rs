//! Browser control foundation (scope G-01/OS-21): persistent per-browser
//! policy with App-only writes, `mcpBrowserControl` grant, loopback-only CDP
//! discovery/RPC, tab leases, fixed actions and native-fallback routing.
pub mod actions;
pub mod cdp;
pub mod config;
pub mod control;
pub mod controller;
pub mod error;
mod js;
pub mod mcp;
pub mod policy;
pub mod route;
mod status;
pub mod types;

pub use cdp::{
    CdpClient, CdpSession, CdpTarget, CdpTimeouts, CdpTransport, DevtoolsEndpoint, LeaseManager,
    TabLease, WsCdpTransport, DEFAULT_DEVTOOLS_ENDPOINT, DEFAULT_LEASE_TTL,
};
pub use config::{BrowserId, BrowserSource, BROWSERS_FILE};
pub use control::{handle_browsers_request, BROWSERS_PATH};
pub use controller::{BrowserController, TransportFactory};
pub use error::BrowserError;
pub use mcp::{execute_browser_action, is_browser_action};
pub use policy::BrowserPolicy;
pub use route::{BrowserOutcome, BrowserRequest, RouteDecision};
