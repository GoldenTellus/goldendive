//! Draw/strokes steps with explicit draw targets (background vs front-mouse).
use serde_json::{json, Map, Value};

use crate::adapter::{MappingClass, MappingError};
use crate::ir::Step;
use crate::openskydive::mapping::err;
use crate::openskydive::mapping::steps::reject_aux;
use crate::validate::{check_polylines, MAX_DRAW_POINTS};

pub(super) fn map_draw(
    step_id: &str,
    object: &Map<String, Value>,
    index: usize,
    background: bool,
) -> Result<Step, MappingError> {
    let verb = if background { "strokes" } else { "draw" };
    reject_aux(object, verb, &[], index)?;
    let value = object.get(verb).expect("verb value");
    check_polylines(value)
        .map_err(|reason| err(MappingClass::DrawTarget, Some(index), Some(verb), reason))?;
    let (op, target) = if background {
        ("canvas.strokes", "background")
    } else {
        ("canvas.draw", "front-mouse")
    };
    let mut args = json!({
        "polylines": value,
        "draw_target": target,
        "coord_space": "px",
        "max_points": MAX_DRAW_POINTS,
    });
    args[verb] = value.clone();
    Ok(Step::new(step_id, op).with_args(args))
}
