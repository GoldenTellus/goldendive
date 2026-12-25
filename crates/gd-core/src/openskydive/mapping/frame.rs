//! Plan frame/max_width validation (coordinate space checks fail closed).
use serde_json::{Map, Value};

use crate::adapter::{MappingClass, MappingError};
use crate::ir::FrameRef;
use crate::openskydive::mapping::{err, OpenSkydiveContext};

pub(crate) fn parse_frame(
    object: &Map<String, Value>,
    ctx: &OpenSkydiveContext<'_>,
    expected_capture: &Option<String>,
    index: Option<usize>,
) -> Result<(Option<FrameRef>, Option<u32>), MappingError> {
    let max_width = match object.get("max_width") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let width = value
                .as_u64()
                .filter(|w| (1..=16384).contains(w))
                .ok_or_else(|| {
                    err(
                        MappingClass::CoordinateSpace,
                        index,
                        Some("max_width"),
                        "max_width must be a whole number from 1 to 16384",
                    )
                })?;
            Some(width as u32)
        }
    };
    let mut frame = ctx.frame.clone();
    if let Some(width) = max_width {
        match frame.as_ref().and_then(|f| f.width) {
            Some(current) if current == width => {}
            Some(current) => {
                return Err(err(
                    MappingClass::CoordinateSpace,
                    index,
                    Some("max_width"),
                    format!(
                        "max_width {width} does not match the frame width {current}; coordinates would need silent rescaling"
                    ),
                ))
            }
            None if frame.is_some() => {
                return Err(err(
                    MappingClass::CoordinateSpace,
                    index,
                    Some("max_width"),
                    "frame width is missing; cannot validate max_width coordinate space",
                ))
            }
            None => {
                frame = Some(FrameRef {
                    seq: None,
                    capture_id: None,
                    display: None,
                    width: Some(width),
                    height: None,
                    scale: None,
                    ts: None,
                })
            }
        }
    }
    if let Some(capture) = expected_capture {
        let frame = frame.get_or_insert(FrameRef {
            seq: None,
            capture_id: None,
            display: None,
            width: None,
            height: None,
            scale: None,
            ts: None,
        });
        match &frame.capture_id {
            Some(existing) if existing != capture => {
                return Err(err(
                    MappingClass::Snapshot,
                    index,
                    Some("capture_id"),
                    format!(
                        "capture_id \"{capture}\" conflicts with frame capture_id \"{existing}\""
                    ),
                ))
            }
            None => frame.capture_id = Some(capture.clone()),
            Some(_) => {}
        }
    }
    Ok((frame, max_width))
}
