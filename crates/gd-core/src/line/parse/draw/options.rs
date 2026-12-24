use serde_json::{json, Map, Value};

use super::super::text::{lower, py_repr};
use super::super::tokens::number;
use super::{
    COLORS, ICONS, MAX_SPEED, MAX_WIDTH, MIN_ALPHA, MIN_SPEED, PACED, REFUSED_ICONS, WIDTHS,
};

fn id_ok(s: &str) -> bool {
    let n = s.chars().count();
    (1..=24).contains(&n)
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn hex_ok(s: &str) -> bool {
    let n = s.chars().count();
    (n == 7 || n == 9) && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn icon_ok(s: &str) -> bool {
    let n = s.chars().count();
    (1..=48).contains(&n)
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.')
}

pub(super) fn options(verb: &str, opts: &[String]) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for o in opts {
        let (raw_key, eq, value) = match o.split_once('=') {
            Some((k, v)) => (k, true, v),
            None => (o.as_str(), false, ""),
        };
        let key = lower(raw_key);
        if o.starts_with('@') || (key == "id" && eq) {
            let name = o.strip_prefix('@').unwrap_or(value);
            if !id_ok(name) {
                return Err(format!(
                    "bad id {}: 1-24 letters, digits, - or _",
                    py_repr(o)
                ));
            }
            out.insert("id".into(), json!(name));
        } else if key == "keep" && !eq {
            out.insert("keep".into(), json!(true));
        } else if key == "straight" && !eq && verb == "arrow" {
            out.insert("straight".into(), json!(true));
        } else if ((key == "color" || key == "colour") && eq)
            || (!eq && COLORS.contains(&key.as_str()))
        {
            let c = if eq { value } else { key.as_str() };
            let cl = lower(c);
            if COLORS.contains(&cl.as_str()) {
                out.insert("color".into(), json!(cl));
            } else if hex_ok(c) {
                if c.chars().count() == 9 {
                    let alpha = i64::from_str_radix(&c[7..], 16).unwrap_or(0);
                    if alpha < MIN_ALPHA {
                        return Err(format!(
                            "color {} is nearly invisible: alpha at least {:02x}",
                            py_repr(c),
                            MIN_ALPHA
                        ));
                    }
                }
                out.insert("color".into(), json!(cl));
            } else {
                return Err(format!(
                    "unknown color {}: use a name (red, orange, yellow, green, mint, teal...) or #RRGGBB",
                    py_repr(c)
                ));
            }
        } else if key == "icon" && eq && ICONS.contains(&verb) {
            if !icon_ok(value) {
                return Err(format!(
                    "bad icon {}: an SF Symbol name like star.fill",
                    py_repr(value)
                ));
            }
            if REFUSED_ICONS.contains(&value) {
                return Err(format!(
                    "icon {} is not allowed: a drawing never wears the system's marks",
                    py_repr(value)
                ));
            }
            out.insert("icon".into(), json!(value));
        } else if key == "width" && eq && WIDTHS.contains(&verb) {
            match number(value) {
                Some(w) if (1..=MAX_WIDTH).contains(&w) => {
                    out.insert("width".into(), json!(w));
                }
                _ => return Err(format!("width must be 1-{MAX_WIDTH}")),
            }
        } else if key == "speed" && eq && PACED.contains(&verb) {
            let speed = match lower(value).as_str() {
                "slow" => Some(300),
                "normal" => Some(700),
                "fast" => Some(1600),
                _ => number(value),
            };
            match speed {
                Some(s) if (MIN_SPEED..=MAX_SPEED).contains(&s) => {
                    out.insert("speed".into(), json!(s));
                }
                _ => {
                    return Err(format!(
                        "speed must be slow, normal, fast or {MIN_SPEED}-{MAX_SPEED}"
                    ));
                }
            }
        } else {
            return Err(format!("unknown {verb} option {}", py_repr(o)));
        }
    }
    Ok(out)
}
