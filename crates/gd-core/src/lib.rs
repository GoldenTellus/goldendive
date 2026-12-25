//! goldendive core contracts: unified Action IR, Executor traits, Engine and lanes.
#![forbid(unsafe_code)]

pub mod action_result;
pub mod adapter;
pub mod coords;
pub mod engine;
pub mod executor;
pub mod fake;
pub mod group;
pub mod ir;
pub mod lanes;
pub mod line;
pub mod openskydive;
pub mod policy;
pub mod queue;
pub mod receipt;
pub mod receipt_wire;
pub mod secret;
pub mod validate;

pub use action_result::{
    action_result, effect_name, from_helper_reply, result_for_error, result_for_step, step_note,
    summarize_effects, ActionResult, EFFECTS,
};
pub use adapter::{command_to_plan, command_to_step, parsed_to_plan, MappingClass, MappingError};
pub use coords::{resolve_step, resolve_target, FrameDims};
pub use engine::{summarize_effect, Engine, PlanOutcome};
pub use executor::{
    CommandSink, CoreError, CoreResult, Executor, Frame, FrameSource, Observation, QuerySource,
    WaitOutcome,
};
pub use fake::FakeExecutor;
pub use group::{GroupOptions, GroupOutcome, PlanResult, DEFAULT_PLAN_TIMEOUT_MS};
pub use ir::{
    is_guide_allowed, is_mutating_op, is_readonly_op, ActionEffect, ActionPlan, Condition,
    CoordSpace, FrameRef, PlanGroup, Receipt, Step, Target,
};
pub use lanes::{classify_step, lane_key, Desk, StepClass};
pub use line::{
    parse_line, Command, Element, ElementTable, LineParser, LineSpace, ParsedLine, Rejected,
};
pub use openskydive::{
    ax_elements, find_element, format_capture_token, group_from_value, outcome_from_result,
    parse_capture_token, parse_effect, plan_from_value, step_from_value,
    summarize_upstream_effects, AxElement, OpenSkydiveContext, OpenSkydiveOutcome,
    OpenSkydiveStepContext,
};
pub use policy::{
    AllowAllConsent, AppAllowlist, CancelToken, CollectEvents, ConsentHook, DenyAllConsent,
    EgressHook, EngineEvent, EventSink, NoopEvents, RunOptions, StaticAllowlist,
};
pub use queue::{
    AbortOutcome, Clock, ConservativeProbe, DeadPidProbe, DeskQueue, Holder, HostProbe, LiveQueue,
    ManualClock, NewSlot, PersistentQueue, Priority, QueueConfig, QueueKind, QueueLease, QueueSlot,
    QueueStatus, RecoveryReport, SteerOutcome, SystemClock,
};
pub use receipt_wire::{receipt_to_result, receipts_to_results, wire_effect};
pub use secret::{
    ChainSecretSource, EnvSecretSource, KeychainBackend, KeychainSecretSource, MapSecretSource,
    SecretSource, SecretValue,
};
pub use validate::{condition_from_json, condition_to_json, validate_step};
