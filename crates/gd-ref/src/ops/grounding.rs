use gd_vision::{parse_pair, parse_pairs, parse_yes, Convention, ImageSize, PixelPoint};
use serde_json::{json, Value};

use crate::ops::common::err;
use crate::protocol::RefError;

fn point_json(p: PixelPoint) -> Value {
    json!({"x": p.x, "y": p.y})
}

fn image_size(args: &Value) -> Result<ImageSize, RefError> {
    let image = args
        .get("image")
        .and_then(Value::as_object)
        .ok_or_else(|| err("bad_request", "grounding.parse requires args.image object"))?;
    let width = image
        .get("width")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| err("bad_request", "image.width must be a positive integer"))?;
    let height = image
        .get("height")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| err("bad_request", "image.height must be a positive integer"))?;
    Ok(ImageSize { width, height })
}

/// Parse a vision grounding answer (diagnostic; gd-vision, not upstream oracle).
pub fn parse(args: &Value) -> Result<Value, RefError> {
    let text = args
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| err("bad_request", "grounding.parse requires string args.text"))?;
    let size = image_size(args)?;
    let convention = match args.get("convention") {
        None | Some(Value::Null) => Convention::Pixels,
        Some(v) => {
            let name = v
                .as_str()
                .ok_or_else(|| err("bad_request", "convention must be a string"))?;
            Convention::parse(name)
                .ok_or_else(|| err("bad_request", format!("unknown convention '{name}'")))?
        }
    };
    let mut points: Vec<Value> = parse_pairs(text, size, convention)
        .into_iter()
        .map(point_json)
        .collect();
    let pair = parse_pair(text, size, convention).map(point_json);
    if points.is_empty() {
        if let Some(p) = &pair {
            points.push(p.clone());
        }
    }
    Ok(json!({
        "points": points,
        "pair": pair,
        "yes": parse_yes(text),
        "convention": convention.as_str(),
        "source": "gd-vision-grounding-diagnostic"
    }))
}
