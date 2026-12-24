//! Platform abstraction: paths, helper discovery, JSONL helper protocol and process identity.
#![forbid(unsafe_code)]

pub mod fake;
pub mod helper;
pub mod paths;
pub mod platform;
pub mod process;

pub use fake::FakeHelper;
pub use helper::{helper_candidates, parse_reply_line, HelperReply, HelperRequest, PlatformError};
pub use paths::{PlatformKind, StatePaths};
pub use process::{match_instance, AppInstance, ProcessIdentity};
