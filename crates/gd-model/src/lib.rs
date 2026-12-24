//! Model provider contracts: stream guard, failure classification, reasoning/speed and fake provider.
#![forbid(unsafe_code)]

pub mod failure;
pub mod guard;
pub mod provider;

pub use failure::{classify_message, classify_status, FailureKind};
pub use guard::{Delta, GuardEvent, StreamGuard};
pub use provider::{FakeProvider, ProviderEvent, ReasoningLevel, Speed};
