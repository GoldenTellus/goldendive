//! In-memory fake native-helper behavior for the `exec.*` ops (diagnostic only).
//!
//! Modeled after OpenSkydive `test/native-fake.js` defaults and `src/executor/native.js`
//! (plus `docs/native-executor.md` error codes: `permission`, `needs_focus`, `not_found`,
//! `invalid_args`, `unimplemented`, `screen_locked`, with `prefix:` error text). No OS,
//! socket, screen or input APIs are touched and nothing is launched.
//!
//! Request shape: `args` is helper-request style `{id?, op?, app?, ...}`; `id` defaults to
//! the outer gd-ref request id and `op` defaults to the op's natural helper op. Each
//! `exec.*` result is a JSONL helper-style reply: `{id, ok:true, source, ...}` or on
//! helper-level failure `{id, ok:false, code?, error, source}`. Malformed outer args are
//! gd-ref `bad_request` errors. State is per-app and deterministic: `frame` increments
//! `seq`, sets `hash = "abc123-<seq>"`; `observe` increments capture ids (`c1`, `c2`, ...);
//! `reset` drops the named app or all apps, so sequences/hashes start over again.
//!
//! - `exec.observe` (`ax`/`observe`): AX text, capture id, optional deterministic frame.
//! - `exec.query` (`window`/`element`/`pid`/`health`): deterministic helper reads.
//! - `exec.frame`: 1x1 PNG, seq/hash, `stream:true` -> `unimplemented`.
//! - `exec.hash`: current hash (`"abc123"` before any frame) and seq.
//! - `exec.reset`: clears app or all state (`{scope, app?, cleared}`).
//! - `exec.act` (`click`/`type`/`key`/`drag`/`scroll`): validated fake actions with
//!   `effect:"unverifiable", route:"fake"`; no input is generated.

mod actions;
mod reads;
mod support;

pub use actions::act;
pub use reads::{frame, hash, observe, query, reset};
pub use support::{ExecState, SOURCE};
