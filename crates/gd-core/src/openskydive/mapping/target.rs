//! Pixel point and element/point target mapping (coordinate spaces + freshness).
use serde_json::Value;

use crate::adapter::{MappingClass, MappingError};
use crate::ir::{CoordSpace, Target};
use crate::openskydive::mapping::{check_token_fresh, err, parse_capture_token, MapCtx};

pub(crate) fn parse_point(
    value: &Value,
    map: &MapCtx<'_>,
    index: usize,
    field: &str,
) -> Result<(f32, f32), MappingError> {
    let (x, y) = match value {
        Value::Array(pair) if pair.len() == 2 => {
            let x = pair[0].as_f64().ok_or_else(|| {
                err(
                    MappingClass::CoordinateSpace,
                    Some(index),
                    Some(field),
                    "point x must be a finite number",
                )
            })?;
            let y = pair[1].as_f64().ok_or_else(|| {
                err(
                    MappingClass::CoordinateSpace,
                    Some(index),
                    Some(field),
                    "point y must be a finite number",
                )
            })?;
            (x, y)
        }
        Value::Object(obj) => {
            if let Some(space) = obj.get("space").and_then(Value::as_str) {
                if space != "px" {
                    return Err(err(
                        MappingClass::CoordinateSpace,
                        Some(index),
                        Some(field),
                        format!(
                            "unsupported coordinate space '{space}': OpenSkydive steps use screenshot pixels and conversion must be explicit"
                        ),
                    ));
                }
            }
            let x = obj.get("x").and_then(Value::as_f64).ok_or_else(|| {
                err(
                    MappingClass::CoordinateSpace,
                    Some(index),
                    Some(field),
                    "point object needs finite x and y",
                )
            })?;
            let y = obj.get("y").and_then(Value::as_f64).ok_or_else(|| {
                err(
                    MappingClass::CoordinateSpace,
                    Some(index),
                    Some(field),
                    "point object needs finite x and y",
                )
            })?;
            (x, y)
        }
        _ => {
            return Err(err(
                MappingClass::CoordinateSpace,
                Some(index),
                Some(field),
                "point must be [x, y] in frame pixels",
            ))
        }
    };
    if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 {
        return Err(err(
            MappingClass::CoordinateSpace,
            Some(index),
            Some(field),
            "point coordinates must be finite and non-negative",
        ));
    }
    if let Some(dims) = map.dims {
        if x > dims.width as f64 || y > dims.height as f64 {
            return Err(err(
                MappingClass::CoordinateSpace,
                Some(index),
                Some(field),
                format!(
                    "point ({x}, {y}) is outside the {}x{} frame",
                    dims.width, dims.height
                ),
            ));
        }
    }
    Ok((x as f32, y as f32))
}

/// Resolve a click/scroll target: pixel point, element index, capture token or AX name.
pub(crate) fn parse_target(
    value: &Value,
    map: &MapCtx<'_>,
    index: usize,
    field: &str,
) -> Result<Target, MappingError> {
    match value {
        Value::Array(_) | Value::Object(_) => {
            let (x, y) = parse_point(value, map, index, field)?;
            Ok(Target::Point {
                x,
                y,
                space: CoordSpace::Px,
            })
        }
        Value::Number(number) => {
            let index_value = number.as_u64().ok_or_else(|| {
                err(
                    MappingClass::ElementTarget,
                    Some(index),
                    Some(field),
                    "element index must be a non-negative whole number",
                )
            })?;
            let index_value = u32::try_from(index_value).map_err(|_| {
                err(
                    MappingClass::ElementTarget,
                    Some(index),
                    Some(field),
                    "element index is too large",
                )
            })?;
            Ok(Target::Element {
                snapshot_id: map.snapshot_id(),
                index: index_value,
            })
        }
        Value::String(raw) => {
            let raw = raw.trim();
            if raw.is_empty() {
                return Err(err(
                    MappingClass::ElementTarget,
                    Some(index),
                    Some(field),
                    "element target must not be empty",
                ));
            }
            if let Some((capture, idx)) = parse_capture_token(raw) {
                check_token_fresh(&capture, map, Some(index), raw)?;
                return Ok(Target::Element {
                    snapshot_id: capture,
                    index: idx,
                });
            }
            let dump = map.ax_dump.ok_or_else(|| {
                err(
                    MappingClass::ElementTarget,
                    Some(index),
                    Some(field),
                    format!(
                        "element target \"{raw}\": no AX tree is available; give a capture token (c7:17), an index, or [x, y]"
                    ),
                )
            })?;
            let idx = crate::openskydive::ax::find_element(dump, raw).map_err(|reason| {
                err(
                    MappingClass::ElementTarget,
                    Some(index),
                    Some(field),
                    reason,
                )
            })?;
            Ok(Target::Element {
                snapshot_id: map.snapshot_id(),
                index: idx,
            })
        }
        _ => Err(err(
            MappingClass::ElementTarget,
            Some(index),
            Some(field),
            "target must be an element index, capture token, AX name or [x, y]",
        )),
    }
}
