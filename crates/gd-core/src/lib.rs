//! goldendive core contracts: unified Action IR, Executor traits, Engine and lanes.
#![forbid(unsafe_code)]

pub mod action_result;
pub mod adapter;
pub mod engine;
pub mod executor;
pub mod fake;
pub mod group;
pub mod ir;
pub mod lanes;
pub mod line;
pub mod receipt_wire;

pub use action_result::{
    action_result, from_helper_reply, result_for_error, result_for_step, step_note,
    summarize_effects, ActionResult, EFFECTS,
};
pub use adapter::{command_to_plan, command_to_step, parsed_to_plan, MappingError};
pub use engine::{summarize_effect, Engine, PlanOutcome};
pub use executor::{
    CommandSink, CoreError, CoreResult, Executor, Frame, FrameSource, Observation, QuerySource,
    WaitOutcome,
};
pub use fake::FakeExecutor;
pub use group::{GroupOutcome, PlanResult, DEFAULT_PLAN_TIMEOUT_MS};
pub use ir::{
    is_guide_allowed, is_mutating_op, is_readonly_op, ActionEffect, ActionPlan, Condition,
    CoordSpace, FrameRef, PlanGroup, Receipt, Step, Target,
};
pub use lanes::{classify_step, lane_key, Desk, StepClass};
pub use line::{
    parse_line, Command, Element, ElementTable, LineParser, LineSpace, ParsedLine, Rejected,
};
pub use receipt_wire::{receipt_to_result, receipts_to_results, wire_effect};
