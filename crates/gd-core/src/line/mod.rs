//! StarDive-compatible line command DSL parser (scope C-06/SD-06).
#![forbid(unsafe_code)]

pub mod incremental;
pub mod parse;
pub mod types;

#[cfg(test)]
mod parser_tests;

pub use incremental::{LineParser, LineSpace};
pub use parse::parse_line;
pub use types::{Command, Element, ElementTable, ParsedLine, Rejected};
