//! StarDive line DSL -> unified Action IR adapter (ADR-0005).

use gd_protocol::Mode;
use serde_json::{json, Value};

use crate::ir::{ActionPlan, CoordSpace, FrameRef, Step, Target};
use crate::line::Command;

/// Explicit non-1:1 classes between upstream DSLs and the Action IR (ADR-0005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingClass {
    /// Coordinate space/scale/bounds cannot be mapped silently.
    CoordinateSpace,
    /// Stateful gestures (hold/modifiers/drag) need explicit fields.
    StatefulGesture,
    /// Units (scroll pages vs pixels, wait ms vs condition, key repeat) are explicit only.
    Units,
    /// Draw target (overlay vs canvas vs front-mouse) must be named.
    DrawTarget,
    /// Verb absent from the target IR (or plugin-only) cannot be approximated.
    MissingVerb,
    /// Receipt/effect shapes differ (5-state, ok, errors).
    Receipt,
    /// Capture/snapshot freshness or token mismatch.
    Snapshot,
    /// Element name/index lookup failed or was ambiguous.
    ElementTarget,
    /// Malformed input shape.
    Validation,
}

impl MappingClass {
    pub fn as_str(self) -> &'static str {
        match self {
            MappingClass::CoordinateSpace => "coordinate_space",
            MappingClass::StatefulGesture => "stateful_gesture",
            MappingClass::Units => "units",
            MappingClass::DrawTarget => "draw_target",
            MappingClass::MissingVerb => "missing_verb",
            MappingClass::Receipt => "receipt",
            MappingClass::Snapshot => "snapshot",
            MappingClass::ElementTarget => "element_target",
            MappingClass::Validation => "validation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingError {
    pub reason: String,
    pub command_index: Option<usize>,
    /// Structured class for non-1:1 mappings; `None` for legacy line-adapter errors.
    pub class: Option<MappingClass>,
    /// Offending input field/key, when known.
    pub field: Option<String>,
}

impl MappingError {
    fn new(reason: impl Into<String>, index: Option<usize>) -> Self {
        Self {
            reason: reason.into(),
            command_index: index,
            class: None,
            field: None,
        }
    }
    pub fn structured(
        class: MappingClass,
        index: Option<usize>,
        field: Option<impl Into<String>>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            reason: reason.into(),
            command_index: index,
            class: Some(class),
            field: field.map(Into::into),
        }
    }
}

fn number(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(Value::as_f64)
}

fn point_target(args: &Value) -> Option<Target> {
    Some(Target::Point {
        x: number(args, "x")? as f32,
        y: number(args, "y")? as f32,
        space: CoordSpace::Px,
    })
}

fn region_target(args: &Value) -> Option<Target> {
    Some(Target::Region {
        x: number(args, "x")? as f32,
        y: number(args, "y")? as f32,
        w: number(args, "w")? as f32,
        h: number(args, "h")? as f32,
        space: CoordSpace::Px,
    })
}

fn element_target(args: &Value) -> Option<Target> {
    let index = args.get("el").and_then(Value::as_u64)? as u32;
    let snapshot_id = args
        .get("table")
        .and_then(Value::as_str)
        .unwrap_or("element-table")
        .to_string();
    Some(Target::Element { snapshot_id, index })
}

fn draw_step(cmd: &Command, step_id: &str, shape: &str) -> Step {
    let mut args = cmd.args.clone();
    if let Some(obj) = args.as_object_mut() {
        obj.insert("shape".into(), Value::String(shape.into()));
    }
    let mut step = Step::new(step_id, "overlay.draw").with_args(args);
    if cmd.verb.starts_with("el_") {
        step.target = element_target(&cmd.args);
    }
    step
}
/// Map one parsed StarDive line command to an IR step (ADR-0005).
pub fn command_to_step(step_id: impl Into<String>, cmd: &Command) -> Result<Step, MappingError> {
    let step_id = step_id.into();
    let a = &cmd.args;
    let err = |what: &str| {
        MappingError::new(format!("{} line missing {what}", cmd.verb), Some(cmd.index))
    };
    let step = match cmd.verb.as_str() {
        "move" => Step::new(&step_id, "pointer.move")
            .with_args(a.clone())
            .with_target(point_target(a).ok_or_else(|| err("X Y"))?),
        "click" | "double" => {
            let mut args = a.clone();
            if cmd.verb == "double" {
                args["count"] = json!(2);
            }
            Step::new(&step_id, "pointer.click")
                .with_args(args)
                .with_target(point_target(a).ok_or_else(|| err("X Y"))?)
        }
        "drag" => Step::new(&step_id, "pointer.drag")
            .with_args(a.clone())
            .with_target(Target::Point {
                x: number(a, "x1").ok_or_else(|| err("X1 Y1 X2 Y2"))? as f32,
                y: number(a, "y1").ok_or_else(|| err("X1 Y1 X2 Y2"))? as f32,
                space: CoordSpace::Px,
            }),
        "scroll" => Step::new(&step_id, "pointer.scroll")
            .with_args(a.clone())
            .with_target(point_target(a).ok_or_else(|| err("X Y"))?),
        "type" => Step::new(&step_id, "text.type").with_args(a.clone()),
        "press" => Step::new(&step_id, "key.chord").with_args(a.clone()),
        "hold" | "release" => {
            let mouse = a.get("key").and_then(Value::as_str) == Some("mouse")
                || a.get("target")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.contains("mouse"));
            let op = if mouse {
                "pointer.button"
            } else if cmd.verb == "hold" {
                "key.down"
            } else {
                "key.up"
            };
            Step::new(&step_id, op).with_args(a.clone())
        }
        "wait" => Step::new(&step_id, "wait.duration").with_args(a.clone()),
        "inspect" => Step::new(&step_id, "observe.region")
            .with_args(a.clone())
            .with_target(region_target(a).ok_or_else(|| err("X Y W H"))?),
        "copy" => Step::new(&step_id, "clipboard.copy")
            .with_args(a.clone())
            .with_target(region_target(a).ok_or_else(|| err("X Y W H"))?),
        "point_at" => {
            let mut step = Step::new(&step_id, "overlay.point").with_args(a.clone());
            if let Some(t) = point_target(a) {
                step.target = Some(t);
            }
            step
        }
        "say" => Step::new(&step_id, "control.say").with_args(a.clone()),
        "done" => Step::new(&step_id, "control.done").with_args(a.clone()),
        "note" => Step::new(&step_id, "memory.note").with_args(a.clone()),
        "open" => Step::new(&step_id, "app.open").with_args(a.clone()),
        "task" => {
            let op = a
                .get("op")
                .or_else(|| a.get("action"))
                .and_then(Value::as_str)
                .unwrap_or("add");
            Step::new(&step_id, format!("task.{op}")).with_args(a.clone())
        }
        "el_press" => Step::new(&step_id, "element.press")
            .with_args(a.clone())
            .with_target(element_target(a).ok_or_else(|| err("#N element"))?),
        "el_focus" => Step::new(&step_id, "element.focus")
            .with_args(a.clone())
            .with_target(element_target(a).ok_or_else(|| err("#N element"))?),
        "el_type" => Step::new(&step_id, "element.type")
            .with_args(a.clone())
            .with_target(element_target(a).ok_or_else(|| err("#N element"))?),
        "box" | "highlight" | "circle" | "ellipse" | "line" | "arrow" | "stroke" | "step"
        | "label" | "card" | "text" | "pen" | "marker" | "erase" | "answer" | "clear" => {
            draw_step(cmd, &step_id, &cmd.verb)
        }
        v if v.starts_with("el_") => draw_step(cmd, &step_id, &v[3..]),
        other => {
            return Err(MappingError::new(
                format!("unsupported command verb: {other}"),
                Some(cmd.index),
            ))
        }
    };
    Ok(step)
}
/// Wrap one parsed command into a single-step ActionPlan.
pub fn command_to_plan(
    plan_id: impl Into<String>,
    mode: Mode,
    step_id: impl Into<String>,
    cmd: &Command,
    frame: Option<FrameRef>,
) -> Result<ActionPlan, MappingError> {
    let step = command_to_step(step_id, cmd)?;
    let mut plan = ActionPlan::new(plan_id, mode, vec![step]);
    plan.frame = frame;
    Ok(plan)
}

/// Map a stream of parsed lines; rejects on the first Rejected/mapping error.
pub fn parsed_to_plan(
    plan_id: impl Into<String>,
    mode: Mode,
    parsed: &[crate::line::ParsedLine],
    frame: Option<FrameRef>,
) -> Result<ActionPlan, MappingError> {
    let mut steps = Vec::with_capacity(parsed.len());
    for item in parsed {
        match item {
            crate::line::ParsedLine::Command(cmd) => {
                steps.push(command_to_step(format!("s{}", cmd.index), cmd)?);
            }
            crate::line::ParsedLine::Rejected(r) => {
                return Err(MappingError::new(
                    format!("rejected line: {}", r.reason),
                    Some(r.index),
                ))
            }
        }
    }
    let mut plan = ActionPlan::new(plan_id, mode, steps);
    plan.frame = frame;
    Ok(plan)
}
