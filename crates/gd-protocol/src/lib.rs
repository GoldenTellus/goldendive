//! goldendive.protocol.v1 wire types and schema checks.
//!
//! Derived from StarDive v0.0.22 (`4ac750f3`) `protocol/freefall-protocol.v1.json`;
//! renamed to `goldendive.protocol.v1`. See NOTICE.md and protocol/README.md.
#![forbid(unsafe_code)]

pub mod event;
pub mod media;
pub mod payload;
pub mod schema;
pub mod schema_validate;
pub mod types;
pub mod wire;
pub mod wire_validate;

pub use event::{BrainEnvelope, Envelope, EventType};
pub use media::{
    DisplaySegmentAssembler, DisplaySegmentBody, DisplaySegmentHeader, MediaHeader, MediaKind,
    SegmentError,
};
pub use payload::{EventPayload, PayloadError};
pub use schema::{
    schema_sha256, BASE_CAPABILITIES, CLIENT_ERRORS, EVENTS, MACOS_OPTIONAL_CAPABILITIES,
    PROTOCOL_ID, PROTOCOL_VERSION, SESSION_PATH,
};
pub use schema_validate::{SchemaError, SchemaValidator, ValidationError, DRAFT_2020_12};
pub use types::{CapabilitySet, ClientError, ErrorEvent, Mode};
pub use wire::{CommandEffect, CommandResult, WireCommand};
pub use wire_validate::validate_wire_command;
