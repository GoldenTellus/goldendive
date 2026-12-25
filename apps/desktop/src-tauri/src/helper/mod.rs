//! Desktop helper process lifecycle: explicit start/stop/status with an
//! in-memory auth token, safe argv, bounded readiness/stop timeouts and
//! single-instance awareness.
//!
//! Nothing here auto-starts the helper on app launch, touches TCC, drivers or
//! LaunchDaemons. The raw auth token is generated at start time, passed only
//! through the child environment and kept in process memory; it is never logged
//! or written to disk.

pub mod auth;
pub mod commands;
pub mod manager;
pub mod process;
pub mod socket;

#[cfg(test)]
mod manager_tests;

pub use auth::{generate_token, redact_token, HelperAuth, SharedHelperAuth};
pub use commands::{helper_start, helper_status, helper_stop};
pub use manager::{
    HelperLifecycleStatus, HelperManager, HelperPreflight, HelperTimeouts, HELPER_TCC_NOTE,
};
pub use process::{ChildProcess, ProcessSpawner, ProcessStatus, SpawnSpec, StdProcessSpawner};
pub use socket::{
    inspect_existing_socket, prepare_socket_dir, resolve_socket_path, ExistingSocket,
    SocketIdentity,
};
