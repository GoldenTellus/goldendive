//! Coordinate-space conversion and snapshot/capture freshness checks (ADR-0005).
//!
//! Conversions happen once at the executor boundary: `norm1000` targets are converted with the
//! plan/frame dimensions into frame pixels before dispatch. Stale `capture_id`/`seq`/element snapshot
//! references fail closed with `stale_context`/`stale_target`; nothing is silently re-based.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use crate::executor::{CoreError, CoreResult, Frame};
use crate::ir::{CoordSpace, FrameRef, Step, Target};

mod convert;

pub use convert::{point_to_px, region_to_px};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameDims {
    pub width: u32,
    pub height: u32,
}

impl FrameDims {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
    pub fn from_ref(frame: &FrameRef) -> Option<Self> {
        Some(Self {
            width: frame.width.filter(|w| *w > 0)?,
            height: frame.height.filter(|h| *h > 0)?,
        })
    }
    pub fn from_frame(frame: &Frame) -> Option<Self> {
        (frame.width > 0 && frame.height > 0).then_some(Self {
            width: frame.width,
            height: frame.height,
        })
    }
}

/// Dimensions used for converting and bounds-checking a plan: explicit plan frame first.
pub fn dims_for(plan_frame: Option<&FrameRef>, current: Option<&Frame>) -> Option<FrameDims> {
    plan_frame
        .and_then(FrameDims::from_ref)
        .or_else(|| current.and_then(FrameDims::from_frame))
}

/// Capture id visible to element-target validation: current frame first, then plan frame.
pub fn capture_id_for(plan_frame: Option<&FrameRef>, current: Option<&Frame>) -> Option<String> {
    current
        .and_then(|f| f.capture_id.clone())
        .filter(|c| !c.trim().is_empty())
        .or_else(|| {
            plan_frame
                .and_then(|f| f.capture_id.clone())
                .filter(|c| !c.trim().is_empty())
        })
}

fn validate_element(snapshot_id: &str, capture_id: Option<&str>) -> CoreResult<()> {
    let snapshot = snapshot_id.trim();
    if snapshot.is_empty() || matches!(snapshot, "ax" | "ax-latest" | "table" | "element-table") {
        return Ok(());
    }
    if let Some(capture) = capture_id.map(str::trim).filter(|c| !c.is_empty()) {
        if snapshot != capture {
            return Err(CoreError::new(
                "stale_target",
                format!(
                    "stale snapshot target: snapshot \"{snapshot}\" does not match current \"{capture}\"; observe again"
                ),
            ));
        }
    }
    Ok(())
}

/// Resolve a target into frame pixels and validate snapshot freshness.
pub fn resolve_target(
    target: &Target,
    dims: Option<FrameDims>,
    capture_id: Option<&str>,
) -> CoreResult<Target> {
    match target {
        Target::Point { x, y, space } => {
            let (px, py) = point_to_px(*x, *y, *space, dims)?;
            Ok(Target::Point {
                x: px,
                y: py,
                space: CoordSpace::Px,
            })
        }
        Target::Region { x, y, w, h, space } => {
            let (px, py, pw, ph) = region_to_px(*x, *y, *w, *h, *space, dims)?;
            Ok(Target::Region {
                x: px,
                y: py,
                w: pw,
                h: ph,
                space: CoordSpace::Px,
            })
        }
        Target::Element { snapshot_id, index } => {
            validate_element(snapshot_id, capture_id)?;
            Ok(Target::Element {
                snapshot_id: snapshot_id.clone(),
                index: *index,
            })
        }
        Target::App { app } => Ok(Target::App { app: app.clone() }),
        Target::Secret { site, account } => Ok(Target::Secret {
            site: site.clone(),
            account: account.clone(),
        }),
    }
}

/// Clone and resolve a step's target into Px, also converting drag end arguments in norm1000.
pub fn resolve_step(
    step: &Step,
    dims: Option<FrameDims>,
    capture_id: Option<&str>,
) -> CoreResult<Step> {
    let mut resolved = step.clone();
    let original_space = match &step.target {
        Some(Target::Point { space, .. }) => Some(*space),
        _ => None,
    };
    if let Some(target) = &step.target {
        resolved.target = Some(resolve_target(target, dims, capture_id)?);
    }
    if original_space == Some(CoordSpace::Norm1000) {
        if let Some(args) = resolved.args.as_object_mut() {
            if let (Some(x2), Some(y2)) = (
                args.get("x2").and_then(Value::as_f64),
                args.get("y2").and_then(Value::as_f64),
            ) {
                let (nx, ny) = point_to_px(x2 as f32, y2 as f32, CoordSpace::Norm1000, dims)?;
                args.insert("x2".into(), Value::from(nx as f64));
                args.insert("y2".into(), Value::from(ny as f64));
            }
        }
    }
    Ok(resolved)
}

/// Validate a plan's `FrameRef` against the freshly read frame (fail closed, never re-base).
pub fn validate_frame_ref(expected: &FrameRef, current: &Frame) -> CoreResult<()> {
    if let (Some(want), Some(got)) = (
        expected.capture_id.as_deref().map(str::trim),
        current.capture_id.as_deref().map(str::trim),
    ) {
        if !want.is_empty() && !got.is_empty() && want != got {
            return Err(CoreError::new(
                "stale_context",
                format!(
                    "stale frame reference: capture_id \"{want}\" does not match current \"{got}\"; observe again"
                ),
            ));
        }
    }
    if let Some(seq) = expected.seq {
        if seq != current.seq {
            return Err(CoreError::new(
                "stale_context",
                format!(
                    "stale frame reference: seq {seq} does not match current frame seq {}; observe again",
                    current.seq
                ),
            ));
        }
    }
    Ok(())
}

static CAPTURE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Allocate a fresh local capture id (`c<n>`) for adapters without a platform snapshot id.
pub fn next_capture_id() -> String {
    format!("c{}", CAPTURE_SEQ.fetch_add(1, Ordering::Relaxed))
}

/// Build a `FrameRef` from an executor frame.
pub fn frame_ref_from_frame(frame: &Frame) -> FrameRef {
    FrameRef {
        seq: Some(frame.seq),
        capture_id: frame.capture_id.clone(),
        display: None,
        width: Some(frame.width),
        height: Some(frame.height),
        scale: None,
        ts: None,
    }
}

#[cfg(test)]
mod tests;
