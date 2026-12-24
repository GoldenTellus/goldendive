use serde_json::{json, Map, Value};

use super::super::common::Bounds;
use super::{needs, num_count, MAX_INK_MOVES, MAX_STROKE_POINTS};

fn put(a: &mut Map<String, Value>, key: &str, v: i64) {
    a.insert(key.into(), json!(v));
}

/// Validate counts and coordinates, filling the geometry args.
pub(super) fn coords(
    verb: &str,
    nums: &[i64],
    bounds: Bounds,
    opts: &Map<String, Value>,
    a: &mut Map<String, Value>,
) -> Result<(), String> {
    let n = nums.len();
    if let Some(count) = num_count(verb) {
        if n != count {
            return Err(needs(verb).into());
        }
    } else if verb == "step" {
        if n != 2 {
            return Err(needs("step").into());
        }
    } else if verb == "stroke" {
        if n % 2 != 0 || !(4..=2 * MAX_STROKE_POINTS).contains(&n) {
            return Err(needs("stroke").into());
        }
    } else if verb == "pen" || verb == "marker" {
        if n % 2 != 0 || !(4..=2 + 2 * MAX_INK_MOVES).contains(&n) {
            return Err(format!(
                "{verb} needs X Y then 1-{MAX_INK_MOVES} moves DX DY"
            ));
        }
    } else if verb == "erase" {
        if n == 0 && opts.contains_key("id") && opts.len() == 1 {
        } else if n != 4 || !opts.is_empty() {
            return Err(needs("erase").into());
        }
    } else if verb == "answer" && n != 0 && n != 2 {
        return Err(needs("answer").into());
    }
    if matches!(verb, "box" | "highlight" | "ellipse") || (verb == "erase" && n == 4) {
        let (x, y, bw, bh) = (nums[0], nums[1], nums[2], nums[3]);
        if !bounds.contains(x, y) {
            return Err(format!("{verb} corner {x},{y} outside screenshot"));
        }
        if bw <= 0 || bh <= 0 {
            return Err(format!("{verb} needs positive W H"));
        }
        if let (Some(w), Some(h)) = (bounds.width, bounds.height) {
            if x + bw > w || y + bh > h {
                return Err(format!("{verb} {x},{y} {bw}x{bh} runs outside screenshot"));
            }
        }
        put(a, "x", x);
        put(a, "y", y);
        put(a, "w", bw);
        put(a, "h", bh);
    } else if verb == "circle" {
        let (x, y, r) = (nums[0], nums[1], nums[2]);
        if !bounds.contains(x, y) {
            return Err(format!("circle centre {x},{y} outside screenshot"));
        }
        if r <= 0 {
            return Err("circle needs a positive R".into());
        }
        if let (Some(w), Some(h)) = (bounds.width, bounds.height) {
            if r > w.max(h) {
                return Err("circle R larger than the screenshot".into());
            }
        }
        put(a, "x", x);
        put(a, "y", y);
        put(a, "r", r);
    } else if verb == "line" || verb == "arrow" {
        let (x1, y1, x2, y2) = (nums[0], nums[1], nums[2], nums[3]);
        if !(bounds.contains(x1, y1) && bounds.contains(x2, y2)) {
            return Err(format!("{verb} point outside screenshot"));
        }
        if (x1, y1) == (x2, y2) {
            return Err(format!("{verb} needs two different points"));
        }
        put(a, "x1", x1);
        put(a, "y1", y1);
        put(a, "x2", x2);
        put(a, "y2", y2);
    } else if verb == "stroke" {
        let pts: Vec<[i64; 2]> = nums.chunks(2).map(|p| [p[0], p[1]]).collect();
        if !pts.iter().all(|p| bounds.contains(p[0], p[1])) {
            return Err("stroke point outside screenshot".into());
        }
        a.insert("pts".into(), json!(pts));
    } else if verb == "pen" || verb == "marker" {
        let (x, y) = (nums[0], nums[1]);
        let moves: Vec<[i64; 2]> = nums[2..].chunks(2).map(|p| [p[0], p[1]]).collect();
        if !bounds.contains(x, y) {
            return Err(format!("{verb} start {x},{y} outside screenshot"));
        }
        let (mut cx, mut cy) = (x, y);
        for m in &moves {
            cx += m[0];
            cy += m[1];
            if !bounds.contains(cx, cy) {
                return Err(format!("{verb} runs outside screenshot at {cx},{cy}"));
            }
        }
        put(a, "x", x);
        put(a, "y", y);
        a.insert("moves".into(), json!(moves));
    } else if n == 2 {
        let (x, y) = (nums[0], nums[1]);
        if !bounds.contains(x, y) {
            return Err(format!("{verb} {x},{y} outside screenshot"));
        }
        put(a, "x", x);
        put(a, "y", y);
    }
    Ok(())
}
