//! StarDive-compatible line command DSL parser (initial subset; see scope C-06/SD-06).
#![forbid(unsafe_code)]

pub mod incremental;
pub mod parse;
pub mod types;

pub use incremental::LineParser;
pub use parse::parse_line;
pub use types::{Command, Element, ElementTable, ParsedLine, Rejected};
