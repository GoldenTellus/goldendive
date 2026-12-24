//! Desktop window state machines (ADR-0001): PanelSpec, HUD phases, Island states, confirm timer.
#![forbid(unsafe_code)]

pub mod confirm;
pub mod hud;
pub mod island;
pub mod windows;

pub use confirm::{ConfirmOutcome, ConfirmTimer};
pub use hud::HudPhase;
pub use island::IslandPhase;
pub use windows::{spec_for, KeyPolicy, PanelLevel, PanelSpec, SharingMode, WindowKind};
