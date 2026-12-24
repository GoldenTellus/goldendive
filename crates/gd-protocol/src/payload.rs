//! Strongly typed payloads for all 35 `goldendive.protocol.v1` events.
//!
//! Mirrors `protocol/schema/goldendive.protocol.v1.json` `$defs`; free-form
//! objects whose schema leaves fields open (pointer, params, target, element)
//! use `serde_json::Value`. Optional fields are omitted when serializing.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::event::EventType;
use crate::types::{ErrorEvent, Mode};
use crate::wire::{CommandResult, WireCommand};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Empty {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pointer {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidePoints {
    pub seq: u32,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Display {
    pub id: u32,
    pub width_pt: f64,
    pub height_pt: f64,
    pub scale: f64,
    pub origin: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Macos,
    Windows,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Capture {
    Screen,
    App,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionCreate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub displays: Option<Vec<Display>>,
    pub modes: Vec<Mode>,
    pub mode: Mode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_backend: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive_consent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture: Option<Capture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmations: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<Platform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_notes: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_proof: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputTextAppend {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer: Option<Pointer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_points: Option<GuidePoints>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routine_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spoken: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_provider: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InputAudioEnd {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer: Option<Pointer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_points: Option<GuidePoints>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discard: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandResults {
    pub results: Vec<CommandResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NackScope {
    UserInput,
    Escape,
    Permission,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputNack {
    pub scope: NackScope,
    pub cmd_ids: Vec<String>,
    pub released: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TaskId {
    Number(i64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAction {
    pub task_id: TaskId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmReply {
    pub confirm_id: String,
    pub approved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxFocus {
    pub role: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_cmd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientState {
    pub held: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frontmost_app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frontmost_bundle: Option<String>,
    pub pointer: Pointer,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive_consent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ax_focus: Option<AxFocus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames_held: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames_held_since: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameMeta {
    pub seq: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_rect: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub windows: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mapping_floor: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captured: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile_grid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile_diff_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile_rgb_diff_ratio: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveStart {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speak: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_replay: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AxLayer {
    Menu,
    Popover,
    Sheet,
    Dialog,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxElement {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<u32>,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_type: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancestor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialog: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<AxLayer>,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenState {
    Foreground,
    Background,
    Hidden,
    Minimized,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DirectoryStatus {
    Ready,
    Missing,
    Ambiguous,
    Stale,
    Pending,
    Opened,
    NotFront,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxResult {
    pub query_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_state: Option<OpenState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_options: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controls_table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_status: Option<DirectoryStatus>,
    pub elements: Vec<AxElement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub windows: Option<Vec<[i64; 4]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<[u32; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxElements {
    pub table: String,
    pub frame_seq: u32,
    pub frame: [u32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elements: Option<Vec<AxElement>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unchanged: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemorySet {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnswerInsert {
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawKind {
    Cleared,
    Dismissed,
    Moved,
    Paused,
    Resumed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawBy {
    User,
    Client,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawEvent {
    pub kind: DrawKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<DrawBy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutinesSet {
    pub routines: Vec<Routine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub name: String,
    pub plan: RoutinePlan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutinePlan {
    pub request: String,
    pub target: String,
    pub steps: Vec<RoutineStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutineAction {
    Press,
    Focus,
    Type,
    Plan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineStep {
    pub action: RoutineAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionCreated {
    pub session: String,
    pub brain: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routines: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discard_audio: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speech_fallback_id: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_segments: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_points: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_local: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_proof: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelUpdated {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nack_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Commands {
    pub cmds: Vec<WireCommand>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_seq: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_ts: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epoch: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readonly_mode: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SafetyOutcome {
    Allow,
    Confirm,
    Block,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SafetyEvent {
    pub cmd_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<SafetyOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_seq: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub withdrawn: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfirmRequest {
    pub confirm_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cmd_id: Option<String>,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<bool>,
    pub countdown_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InkShape {
    Circle,
    Rect,
    Arrow,
    Line,
    Text,
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoordSpace {
    #[serde(rename = "pixels")]
    Pixels,
    #[serde(rename = "norm_1000")]
    Norm1000,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InkDraw {
    pub shape: InkShape,
    pub params: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_seq: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coord_space: Option<CoordSpace>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_ts: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epoch: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl_ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Say {
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Active,
    Queued,
    Done,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskOrigin {
    User,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TaskNotes {
    Lines(Vec<String>),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskUpdated {
    pub task_id: TaskId,
    pub state: TaskState,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<TaskNotes>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_input: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routine: Option<RoutinePlan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<TaskOrigin>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClockReport {
    pub cmd_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inf: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disp: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fb: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveState {
    pub on: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveRole {
    User,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveTranscript {
    pub role: LiveRole,
    pub text: String,
    #[serde(rename = "final", skip_serializing_if = "Option::is_none")]
    pub final_: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_seq: Option<u32>,
}

impl LiveTranscript {
    /// `final` is a Rust keyword; this is the schema field accessor.
    pub fn is_final(&self) -> Option<bool> {
        self.final_
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveActivity {
    pub who: LiveRole,
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interrupted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manual_input: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancel_actions: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DirectorySide {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DirectoryGesture {
    Open,
    Double,
    Shortcut,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxQuery {
    pub query_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_cmd_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_side: Option<DirectorySide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_names: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_choice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controls_frame: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_frame: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_gesture: Option<DirectoryGesture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameRequest {
    pub max_edge: u32,
}

/// Typed data payload for one of the 35 protocol events.
#[derive(Debug, Clone, PartialEq)]
pub enum EventPayload {
    SessionCreate(SessionCreate),
    InputTextAppend(InputTextAppend),
    InputAudioEnd(InputAudioEnd),
    CommandResults(CommandResults),
    InputNack(InputNack),
    TaskAction(TaskAction),
    ConfirmReply(ConfirmReply),
    ClientState(ClientState),
    FrameMeta(FrameMeta),
    LiveStart(LiveStart),
    LiveStop(Empty),
    AxResult(AxResult),
    AxElements(AxElements),
    MemorySet(MemorySet),
    AnswerInsert(AnswerInsert),
    DrawEvent(DrawEvent),
    RoutinesSet(RoutinesSet),
    SessionCreated(SessionCreated),
    LabelUpdated(LabelUpdated),
    Commands(Commands),
    SafetyEvent(SafetyEvent),
    ConfirmRequest(ConfirmRequest),
    InkDraw(InkDraw),
    Say(Say),
    TaskUpdated(TaskUpdated),
    ClockReport(ClockReport),
    Error(ErrorEvent),
    LiveState(LiveState),
    LiveTranscript(LiveTranscript),
    LiveActivity(LiveActivity),
    AxQuery(AxQuery),
    FrameRequest(FrameRequest),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadError {
    pub event_type: EventType,
    pub message: String,
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} payload: {}", self.event_type.as_str(), self.message)
    }
}

impl std::error::Error for PayloadError {}

impl EventPayload {
    /// The payload kind's canonical event type. Shared payloads (task actions and
    /// safety events) report their first event type; keep the envelope's own
    /// `EventType` when the exact variant matters.
    pub fn event_type(&self) -> EventType {
        match self {
            EventPayload::SessionCreate(_) => EventType::SessionCreate,
            EventPayload::InputTextAppend(_) => EventType::InputTextAppend,
            EventPayload::InputAudioEnd(_) => EventType::InputAudioEnd,
            EventPayload::CommandResults(_) => EventType::ComputerCommandResults,
            EventPayload::InputNack(_) => EventType::ComputerInputNack,
            EventPayload::TaskAction(_) => EventType::TaskActivate,
            EventPayload::ConfirmReply(_) => EventType::ConfirmReply,
            EventPayload::ClientState(_) => EventType::ClientState,
            EventPayload::FrameMeta(_) => EventType::MediaFrameMeta,
            EventPayload::LiveStart(_) => EventType::LiveStart,
            EventPayload::LiveStop(_) => EventType::LiveStop,
            EventPayload::AxResult(_) => EventType::AxResult,
            EventPayload::AxElements(_) => EventType::AxElements,
            EventPayload::MemorySet(_) => EventType::MemorySet,
            EventPayload::AnswerInsert(_) => EventType::AnswerInsert,
            EventPayload::DrawEvent(_) => EventType::DrawEvent,
            EventPayload::RoutinesSet(_) => EventType::RoutinesSet,
            EventPayload::SessionCreated(_) => EventType::SessionCreated,
            EventPayload::LabelUpdated(_) => EventType::ComputerLabelUpdated,
            EventPayload::Commands(_) => EventType::ComputerCommands,
            EventPayload::SafetyEvent(_) => EventType::ComputerSafetyStarted,
            EventPayload::ConfirmRequest(_) => EventType::ConfirmRequest,
            EventPayload::InkDraw(_) => EventType::InkDraw,
            EventPayload::Say(_) => EventType::Say,
            EventPayload::TaskUpdated(_) => EventType::TaskUpdated,
            EventPayload::ClockReport(_) => EventType::ClockReport,
            EventPayload::Error(_) => EventType::Error,
            EventPayload::LiveState(_) => EventType::LiveState,
            EventPayload::LiveTranscript(_) => EventType::LiveTranscript,
            EventPayload::LiveActivity(_) => EventType::LiveActivity,
            EventPayload::AxQuery(_) => EventType::AxQuery,
            EventPayload::FrameRequest(_) => EventType::FrameRequest,
        }
    }

    /// Serialize just the payload data object (the envelope's `data`).
    pub fn to_value(&self) -> Result<Value, serde_json::Error> {
        match self {
            EventPayload::SessionCreate(v) => serde_json::to_value(v),
            EventPayload::InputTextAppend(v) => serde_json::to_value(v),
            EventPayload::InputAudioEnd(v) => serde_json::to_value(v),
            EventPayload::CommandResults(v) => serde_json::to_value(v),
            EventPayload::InputNack(v) => serde_json::to_value(v),
            EventPayload::TaskAction(v) => serde_json::to_value(v),
            EventPayload::ConfirmReply(v) => serde_json::to_value(v),
            EventPayload::ClientState(v) => serde_json::to_value(v),
            EventPayload::FrameMeta(v) => serde_json::to_value(v),
            EventPayload::LiveStart(v) => serde_json::to_value(v),
            EventPayload::LiveStop(v) => serde_json::to_value(v),
            EventPayload::AxResult(v) => serde_json::to_value(v),
            EventPayload::AxElements(v) => serde_json::to_value(v),
            EventPayload::MemorySet(v) => serde_json::to_value(v),
            EventPayload::AnswerInsert(v) => serde_json::to_value(v),
            EventPayload::DrawEvent(v) => serde_json::to_value(v),
            EventPayload::RoutinesSet(v) => serde_json::to_value(v),
            EventPayload::SessionCreated(v) => serde_json::to_value(v),
            EventPayload::LabelUpdated(v) => serde_json::to_value(v),
            EventPayload::Commands(v) => serde_json::to_value(v),
            EventPayload::SafetyEvent(v) => serde_json::to_value(v),
            EventPayload::ConfirmRequest(v) => serde_json::to_value(v),
            EventPayload::InkDraw(v) => serde_json::to_value(v),
            EventPayload::Say(v) => serde_json::to_value(v),
            EventPayload::TaskUpdated(v) => serde_json::to_value(v),
            EventPayload::ClockReport(v) => serde_json::to_value(v),
            EventPayload::Error(v) => serde_json::to_value(v),
            EventPayload::LiveState(v) => serde_json::to_value(v),
            EventPayload::LiveTranscript(v) => serde_json::to_value(v),
            EventPayload::LiveActivity(v) => serde_json::to_value(v),
            EventPayload::AxQuery(v) => serde_json::to_value(v),
            EventPayload::FrameRequest(v) => serde_json::to_value(v),
        }
    }

    /// Decode the `data` object for an envelope's event type.
    pub fn from_value(event_type: EventType, data: Value) -> Result<Self, PayloadError> {
        use EventType as E;
        let bad = |e: serde_json::Error| PayloadError {
            event_type,
            message: e.to_string(),
        };
        match event_type {
            E::SessionCreate => serde_json::from_value(data)
                .map(EventPayload::SessionCreate)
                .map_err(bad),
            E::InputTextAppend => serde_json::from_value(data)
                .map(EventPayload::InputTextAppend)
                .map_err(bad),
            E::InputAudioEnd => serde_json::from_value(data)
                .map(EventPayload::InputAudioEnd)
                .map_err(bad),
            E::ComputerCommandResults => serde_json::from_value(data)
                .map(EventPayload::CommandResults)
                .map_err(bad),
            E::ComputerInputNack => serde_json::from_value(data)
                .map(EventPayload::InputNack)
                .map_err(bad),
            E::TaskActivate | E::TaskDismiss | E::TaskFinish => serde_json::from_value(data)
                .map(EventPayload::TaskAction)
                .map_err(bad),
            E::ConfirmReply => serde_json::from_value(data)
                .map(EventPayload::ConfirmReply)
                .map_err(bad),
            E::ClientState => serde_json::from_value(data)
                .map(EventPayload::ClientState)
                .map_err(bad),
            E::MediaFrameMeta => serde_json::from_value(data)
                .map(EventPayload::FrameMeta)
                .map_err(bad),
            E::LiveStart => serde_json::from_value(data)
                .map(EventPayload::LiveStart)
                .map_err(bad),
            E::LiveStop => serde_json::from_value(data)
                .map(EventPayload::LiveStop)
                .map_err(bad),
            E::AxResult => serde_json::from_value(data)
                .map(EventPayload::AxResult)
                .map_err(bad),
            E::AxElements => serde_json::from_value(data)
                .map(EventPayload::AxElements)
                .map_err(bad),
            E::MemorySet => serde_json::from_value(data)
                .map(EventPayload::MemorySet)
                .map_err(bad),
            E::AnswerInsert => serde_json::from_value(data)
                .map(EventPayload::AnswerInsert)
                .map_err(bad),
            E::DrawEvent => serde_json::from_value(data)
                .map(EventPayload::DrawEvent)
                .map_err(bad),
            E::RoutinesSet => serde_json::from_value(data)
                .map(EventPayload::RoutinesSet)
                .map_err(bad),
            E::SessionCreated => serde_json::from_value(data)
                .map(EventPayload::SessionCreated)
                .map_err(bad),
            E::ComputerLabelUpdated => serde_json::from_value(data)
                .map(EventPayload::LabelUpdated)
                .map_err(bad),
            E::ComputerCommands => serde_json::from_value(data)
                .map(EventPayload::Commands)
                .map_err(bad),
            E::ComputerSafetyStarted | E::ComputerSafetyFinished => serde_json::from_value(data)
                .map(EventPayload::SafetyEvent)
                .map_err(bad),
            E::ConfirmRequest => serde_json::from_value(data)
                .map(EventPayload::ConfirmRequest)
                .map_err(bad),
            E::InkDraw => serde_json::from_value(data)
                .map(EventPayload::InkDraw)
                .map_err(bad),
            E::Say => serde_json::from_value(data)
                .map(EventPayload::Say)
                .map_err(bad),
            E::TaskUpdated => serde_json::from_value(data)
                .map(EventPayload::TaskUpdated)
                .map_err(bad),
            E::ClockReport => serde_json::from_value(data)
                .map(EventPayload::ClockReport)
                .map_err(bad),
            E::Error => serde_json::from_value(data)
                .map(EventPayload::Error)
                .map_err(bad),
            E::LiveState => serde_json::from_value(data)
                .map(EventPayload::LiveState)
                .map_err(bad),
            E::LiveTranscript => serde_json::from_value(data)
                .map(EventPayload::LiveTranscript)
                .map_err(bad),
            E::LiveActivity => serde_json::from_value(data)
                .map(EventPayload::LiveActivity)
                .map_err(bad),
            E::AxQuery => serde_json::from_value(data)
                .map(EventPayload::AxQuery)
                .map_err(bad),
            E::FrameRequest => serde_json::from_value(data)
                .map(EventPayload::FrameRequest)
                .map_err(bad),
        }
    }
}

impl crate::event::Envelope {
    /// Decode this envelope's `data` using its event type.
    pub fn decode(&self) -> Result<EventPayload, PayloadError> {
        EventPayload::from_value(self.event_type, self.data.clone())
    }

    /// Build an envelope from a typed payload (canonical event type).
    pub fn from_payload(payload: EventPayload) -> Result<Self, serde_json::Error> {
        Ok(Self {
            event_type: payload.event_type(),
            id: None,
            session: None,
            ts: None,
            data: payload.to_value()?,
        })
    }
}
