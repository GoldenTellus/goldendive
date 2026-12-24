//! Line parser implementation split into focused modules.

mod clean;
mod commands;
mod common;
mod digits;
mod draw;
mod elements;
mod entry;
mod grid;
mod input;
mod key_aliases;
mod keys;
mod links;
mod links_ip;
mod strings;
mod syntax;
mod text;
mod tokens;

#[cfg(test)]
mod draw_tests;
#[cfg(test)]
mod tests;

pub use entry::parse_line;

pub(super) use grid::{grid_to_frame, GRID};
pub(super) use text::strip;

pub(super) fn is_verb(v: &str) -> bool {
    common::BASE_VERBS.contains(&v) || draw::is_draw_verb(v)
}
