use serde_json::{json, Value};

use crate::line::types::{Command, ElementTable, ParsedLine, Rejected};

const MAX_WAIT_MS: u64 = 10_000;
const MAX_TYPE_CHARS: usize = 2_000;
const MAX_POINT_CHARS: usize = 200;
const MAX_OPEN_CHARS: usize = 200;
const MAX_LABEL_CHARS: usize = 120;
const MAX_ELEMENT_ID: u32 = 100_000;

pub fn parse_line(
    line: &str,
    width: Option<u32>,
    height: Option<u32>,
    index: usize,
    elements: Option<&ElementTable>,
) -> Option<ParsedLine> {
    let raw = clean(line);
    if raw.is_empty() || raw.starts_with('#') || raw.starts_with("//") {
        return None;
    }
    let (word, rest) = split_verb(&raw)?;
    let upper = word.chars().next().is_some_and(char::is_uppercase);
    let mut verb = alias(&word.to_ascii_lowercase());
    let mut rest = rest.trim().to_string();

    if verb == "ink" {
        let (sub, sub_rest) = split_verb(&rest)?;
        let sub = alias(&sub.to_ascii_lowercase());
        if !DRAW_VERBS.contains(&sub.as_str()) {
            return if upper {
                None
            } else {
                Some(reject(&raw, "ink needs a shape", index))
            };
        }
        verb = sub;
        rest = sub_rest.trim().to_string();
    }

    let rejected = |reason: &str| {
        Some(ParsedLine::Rejected(Rejected {
            raw: raw.clone(),
            reason: reason.into(),
            index,
        }))
    };
    let cmd = |v: &str, args: Value| {
        Some(ParsedLine::Command(Command {
            verb: v.into(),
            args,
            line: raw.clone(),
            index,
        }))
    };
    let in_bounds = |x: i64, y: i64| {
        if x < 0 || y < 0 {
            return false;
        }
        match (width, height) {
            (Some(w), Some(h)) => x < i64::from(w) && y < i64::from(h),
            _ => true,
        }
    };

    if verb == "focus"
        || (matches!(verb.as_str(), "press" | "click" | "type" | "point") && rest.starts_with('#'))
    {
        return parse_element(&verb, &rest, &raw, index, upper, elements);
    }

    if verb == "point" && starts_number(&rest) {
        let mut parts = rest.splitn(3, |c: char| c.is_whitespace() || c == ',');
        let x: i64 = parts
            .next()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(i64::MIN);
        let y: i64 = parts
            .next()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(i64::MIN);
        if x == i64::MIN || y == i64::MIN || !in_bounds(x, y) {
            return if upper {
                None
            } else {
                rejected("point needs in-bounds X Y")
            };
        }
        let label = match parts.next() {
            Some(tail) => match parse_label(tail) {
                Some(l) => l,
                None => return rejected("point takes an optional quoted label"),
            },
            None => String::new(),
        };
        return cmd("point_at", json!({"x": x, "y": y, "label": label}));
    }

    if DRAW_VERBS.contains(&verb.as_str()) {
        return parse_draw(&verb, &rest, &raw, index, upper);
    }

    if matches!(
        verb.as_str(),
        "type" | "say" | "done" | "note" | "point" | "open"
    ) {
        let text = match unquote(&rest) {
            Ok(t) => t,
            Err(()) => return rejected("unterminated quoted string"),
        };
        if upper && !is_quoted(&rest) {
            return None;
        }
        if verb == "type" && text.is_empty() {
            return rejected("type needs text");
        }
        if verb == "type" && text.chars().count() > MAX_TYPE_CHARS {
            return rejected("type text too long");
        }
        if verb == "point" && (text.trim().is_empty() || text.chars().count() > MAX_POINT_CHARS) {
            return rejected("point needs a short instruction");
        }
        if verb == "open" && (text.trim().is_empty() || text.chars().count() > MAX_OPEN_CHARS) {
            return rejected("open needs an app, folder or link");
        }
        return cmd(&verb, json!({"text": text}));
    }

    let tokens: Vec<&str> = rest
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    match verb.as_str() {
        "move" | "double" => {
            let Some((x, y)) = two_nums(&tokens) else {
                return if upper { None } else { rejected("needs X Y") };
            };
            if !in_bounds(x, y) {
                return rejected("coordinates outside screenshot");
            }
            cmd(&verb, json!({"x": x, "y": y}))
        }
        "click" => {
            let (button, count) = parse_click_tail(&tokens, 2);
            let Some((x, y)) = two_nums(&tokens) else {
                return if upper { None } else { rejected("needs X Y") };
            };
            if !in_bounds(x, y) {
                return rejected("coordinates outside screenshot");
            }
            cmd(
                "click",
                json!({"x": x, "y": y, "button": button, "count": count}),
            )
        }
        "drag" => {
            let Some(vals) = four_nums(&tokens) else {
                return if upper {
                    None
                } else {
                    rejected("drag needs X1 Y1 X2 Y2")
                };
            };
            if !in_bounds(vals[0], vals[1]) || !in_bounds(vals[2], vals[3]) {
                return rejected("drag coordinates outside screenshot");
            }
            cmd(
                "drag",
                json!({"from": [vals[0], vals[1]], "to": [vals[2], vals[3]]}),
            )
        }
        "scroll" => {
            let Some(vals) = four_nums(&tokens) else {
                return if upper {
                    None
                } else {
                    rejected("scroll needs X Y DX DY")
                };
            };
            if !in_bounds(vals[0], vals[1]) {
                return rejected("scroll anchor outside screenshot");
            }
            cmd(
                "scroll",
                json!({"x": vals[0], "y": vals[1], "dx": vals[2], "dy": vals[3]}),
            )
        }
        "wait" => {
            let ms: i64 = tokens.first().and_then(|s| s.parse().ok()).unwrap_or(-1);
            if !(0..=MAX_WAIT_MS as i64).contains(&ms) {
                return rejected("wait needs 0..10000 ms");
            }
            cmd("wait", json!({"ms": ms}))
        }
        "inspect" | "copy" => {
            let Some(vals) = four_nums(&tokens) else {
                return rejected("needs X Y W H");
            };
            if vals[2] <= 0 || vals[3] <= 0 || !in_bounds(vals[0], vals[1]) {
                return rejected("invalid rectangle");
            }
            if verb == "copy" && (vals[2] < 8 || vals[3] < 8) {
                return rejected("copy rectangle too small");
            }
            cmd(
                &verb,
                json!({"x": vals[0], "y": vals[1], "w": vals[2], "h": vals[3]}),
            )
        }
        "press" => {
            let raw_keys = tokens.first().copied().unwrap_or("");
            if raw_keys.is_empty() {
                return rejected("press needs KEY[+KEY]");
            }
            let keys: Vec<&str> = raw_keys.split('+').filter(|k| !k.is_empty()).collect();
            if keys.is_empty() {
                return rejected("press needs KEY[+KEY]");
            }
            cmd("press", json!({"keys": keys, "combo": raw_keys}))
        }
        "hold" | "release" => {
            let target = tokens.join(" ");
            if target.is_empty() {
                return rejected("hold/release needs a key or mouse button");
            }
            cmd(&verb, json!({"target": target}))
        }
        "task" => {
            let sub = tokens.first().copied().unwrap_or("");
            match sub {
                "add" | "activate" | "done" => cmd(
                    "task",
                    json!({"action": sub, "text": tokens[1..].join(" ")}),
                ),
                _ => rejected("task needs add|activate|done"),
            }
        }
        "open" => cmd("open", json!({"text": rest})),
        _ => None,
    }
}

fn parse_element(
    verb: &str,
    rest: &str,
    raw: &str,
    index: usize,
    _upper: bool,
    elements: Option<&ElementTable>,
) -> Option<ParsedLine> {
    let rejected = |reason: &str| {
        Some(ParsedLine::Rejected(Rejected {
            raw: raw.into(),
            reason: reason.into(),
            index,
        }))
    };
    let body = rest.strip_prefix('#')?;
    let digits_len = body.chars().take_while(char::is_ascii_digit).count();
    let n: u32 = body[..digits_len].parse().ok()?;
    let tail = body[digits_len..].trim();
    if n == 0 || n > MAX_ELEMENT_ID {
        return rejected("element id out of range");
    }
    if verb == "point" {
        let label = parse_label(tail).unwrap_or_default();
        return check_el("el_point", n, Some(&label), None, raw, index, elements);
    }
    if verb == "focus" {
        if !tail.is_empty() {
            return rejected("focus #N takes no options");
        }
        return check_el("el_focus", n, None, None, raw, index, elements);
    }
    if verb == "press" || verb == "click" {
        if !tail.is_empty() {
            return rejected("press #N takes no options");
        }
        return check_el("el_press", n, None, None, raw, index, elements);
    }
    // type #N "text"
    if !is_quoted(tail) {
        return rejected("type #N needs quoted text");
    }
    let text = unquote(tail).unwrap_or_default();
    if text.is_empty() {
        return rejected("type needs text");
    }
    if text.chars().count() > MAX_TYPE_CHARS {
        return rejected("type text too long");
    }
    check_el("el_type", n, None, Some(&text), raw, index, elements)
}

fn check_el(
    verb: &str,
    n: u32,
    label: Option<&str>,
    text: Option<&str>,
    raw: &str,
    index: usize,
    elements: Option<&ElementTable>,
) -> Option<ParsedLine> {
    let rejected = |reason: &str| {
        Some(ParsedLine::Rejected(Rejected {
            raw: raw.into(),
            reason: reason.into(),
            index,
        }))
    };
    let Some(table) = elements else {
        return rejected("no element table this turn; use coordinates");
    };
    let Some(el) = table.get(&n) else {
        return rejected("no element in the table");
    };
    if matches!(verb, "el_press" | "el_type") && !el.enabled {
        return rejected("element is disabled");
    }
    if verb == "el_type" && !el.can_type {
        return rejected("client cannot insert text in this element");
    }
    let mut args = json!({"el": n});
    if let Some(label) = label {
        args["label"] = json!(label);
    }
    if let Some(text) = text {
        args["text"] = json!(text);
    }
    let line = match (verb, text) {
        ("el_type", Some(t)) => format!("type #{} \"{}\"", n, t.replace('"', "\\\"")),
        ("el_point", _) => format!("point #{}", n),
        ("el_focus", _) => format!("focus #{}", n),
        _ => format!("press #{}", n),
    };
    Some(ParsedLine::Command(Command {
        verb: verb.into(),
        args,
        line,
        index,
    }))
}

const DRAW_VERBS: [&str; 16] = [
    "box",
    "highlight",
    "circle",
    "ellipse",
    "line",
    "arrow",
    "stroke",
    "step",
    "label",
    "card",
    "text",
    "pen",
    "marker",
    "erase",
    "answer",
    "clear",
];

fn num_json(v: f64) -> Value {
    if v.fract() == 0.0 && v >= i64::MIN as f64 && v <= i64::MAX as f64 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

fn parse_draw(verb: &str, rest: &str, raw: &str, index: usize, upper: bool) -> Option<ParsedLine> {
    let rejected = |reason: &str| {
        Some(ParsedLine::Rejected(Rejected {
            raw: raw.into(),
            reason: reason.into(),
            index,
        }))
    };
    if verb == "clear" {
        if !rest.trim().is_empty() {
            return rejected("clear takes no arguments");
        }
        return Some(ParsedLine::Command(Command {
            verb: "clear".into(),
            args: json!({}),
            line: raw.into(),
            index,
        }));
    }
    if verb == "erase" {
        return Some(ParsedLine::Command(Command {
            verb: "erase".into(),
            args: json!({"target": rest}),
            line: raw.into(),
            index,
        }));
    }
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let numeric: Vec<f64> = tokens
        .iter()
        .take_while(|t| t.parse::<f64>().is_ok())
        .map(|t| t.parse().unwrap_or(0.0))
        .collect();
    let text = tokens[numeric.len()..].join(" ");
    let n = |i: usize| num_json(numeric[i]);
    let required = match verb {
        "box" | "highlight" | "ellipse" | "card" | "line" | "arrow" => 4,
        "circle" | "step" => 3,
        "label" | "text" => 2,
        "answer" => {
            if rest.trim_start().starts_with('"') {
                0
            } else {
                2
            }
        }
        _ => 0,
    };
    if numeric.len() < required {
        return if upper {
            None
        } else {
            rejected("draw needs coordinates")
        };
    }
    match verb {
        "box" | "highlight" | "ellipse" | "card" => Some(ParsedLine::Command(Command {
            verb: verb.into(),
            args: json!({"x": n(0), "y": n(1), "w": n(2), "h": n(3), "text": if verb == "card" { text } else { String::new() }}),
            line: raw.into(),
            index,
        })),
        "circle" => Some(ParsedLine::Command(Command {
            verb: "circle".into(),
            args: json!({"x": n(0), "y": n(1), "r": n(2)}),
            line: raw.into(),
            index,
        })),
        "line" | "arrow" => Some(ParsedLine::Command(Command {
            verb: verb.into(),
            args: json!({"x1": n(0), "y1": n(1), "x2": n(2), "y2": n(3)}),
            line: raw.into(),
            index,
        })),
        "step" => Some(ParsedLine::Command(Command {
            verb: "step".into(),
            args: json!({"step": n(0), "x": n(1), "y": n(2)}),
            line: raw.into(),
            index,
        })),
        "label" | "text" | "answer" => Some(ParsedLine::Command(Command {
            verb: verb.into(),
            args: json!({"text": text}),
            line: raw.into(),
            index,
        })),
        "stroke" => {
            if numeric.len() < 4 || numeric.len() % 2 != 0 {
                return rejected("stroke needs at least 2 points");
            }
            Some(ParsedLine::Command(Command {
                verb: "stroke".into(),
                args: json!({"points": numeric.iter().map(|v| num_json(*v)).collect::<Vec<_>>()}),
                line: raw.into(),
                index,
            }))
        }
        "pen" | "marker" => Some(ParsedLine::Command(Command {
            verb: verb.into(),
            args: json!({"numbers": numeric.iter().map(|v| num_json(*v)).collect::<Vec<_>>()}),
            line: raw.into(),
            index,
        })),
        _ => None,
    }
}

fn clean(line: &str) -> String {
    let mut s = line.trim();
    while let Some(stripped) = s.strip_prefix(['-', '*', '•']) {
        s = stripped.trim_start();
    }
    if let Some(dot) = s.find(['.', ')']) {
        if dot > 0 && s[..dot].chars().all(|c| c.is_ascii_digit()) {
            s = s[dot + 1..].trim_start();
        }
    }
    s.trim_matches('`').trim().replace(['“', '”'], "\"")
}

fn split_verb(s: &str) -> Option<(String, &str)> {
    let Some(end) = s.find(|c: char| !c.is_ascii_alphabetic() && c != '_') else {
        return if s.is_empty() {
            None
        } else {
            Some((s.to_string(), ""))
        };
    };
    if end == 0 {
        // verb followed directly by non-space (e.g. click(1,2))
        let end2 = s
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(s.len());
        if end2 == 0 {
            return None;
        }
        let rest = &s[end2..];
        return Some((
            s[..end2].to_string(),
            rest.trim_start_matches(['(', ' ', ':']),
        ));
    }
    Some((s[..end].to_string(), &s[end..]))
}

fn alias(verb: &str) -> String {
    match verb {
        "doubleclick" | "double_click" | "dblclick" => "double",
        "rightclick" | "right_click" => "click",
        "mouse_move" | "hover" => "move",
        "key" | "hotkey" | "keypress" => "press",
        "sleep" => "wait",
        "finish" => "done",
        "write" => "type",
        "rect" | "rectangle" => "box",
        "oval" => "ellipse",
        "polyline" => "stroke",
        "highlighter" => "marker",
        "badge" => "step",
        "eraser" => "erase",
        "callout" => "card",
        other => other,
    }
    .to_string()
}

fn starts_number(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with(|c: char| c.is_ascii_digit() || c == '-')
}

fn is_quoted(s: &str) -> bool {
    let t = s.trim();
    t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
}

fn unquote(s: &str) -> Result<String, ()> {
    let t = s.trim();
    let body = t.strip_prefix(':').map(str::trim_start).unwrap_or(t);
    if body.is_empty() {
        return Ok(String::new());
    }
    if let Some(inner) = body.strip_prefix('"') {
        let Some(inner) = inner.strip_suffix('"') else {
            return Err(());
        };
        return unescape(inner);
    }
    if let Some(inner) = body.strip_prefix('\'') {
        let Some(inner) = inner.strip_suffix('\'') else {
            return Err(());
        };
        return unescape(inner);
    }
    if body.contains('"') {
        return Err(());
    }
    Ok(body.to_string())
}

fn unescape(s: &str) -> Result<String, ()> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => return Err(()),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_label(tail: &str) -> Option<String> {
    let t = tail.trim().trim_start_matches(':').trim();
    if t.is_empty() {
        return Some(String::new());
    }
    let inner = unquote(t).ok()?;
    if !is_quoted(t) || inner.chars().count() > MAX_LABEL_CHARS {
        return None;
    }
    Some(inner)
}

fn two_nums(tokens: &[&str]) -> Option<(i64, i64)> {
    if tokens.len() < 2 {
        return None;
    }
    Some((tokens[0].parse().ok()?, tokens[1].parse().ok()?))
}

fn four_nums(tokens: &[&str]) -> Option<[i64; 4]> {
    if tokens.len() < 4 {
        return None;
    }
    Some([
        tokens[0].parse().ok()?,
        tokens[1].parse().ok()?,
        tokens[2].parse().ok()?,
        tokens[3].parse().ok()?,
    ])
}

fn parse_click_tail(tokens: &[&str], start: usize) -> (&'static str, u8) {
    let mut button = "left";
    let mut count = 1;
    for tok in tokens.get(start..).unwrap_or(&[]) {
        match *tok {
            "left" | "right" | "middle" => {
                button = match *tok {
                    "right" => "right",
                    "middle" => "middle",
                    _ => "left",
                }
            }
            "x2" | "2" => count = 2,
            "x3" | "3" => count = 3,
            other if other.starts_with('x') && other[1..].chars().all(|c| c.is_ascii_digit()) => {
                count = other[1..].parse().unwrap_or(1)
            }
            _ => {}
        }
    }
    (button, count)
}

fn reject(raw: &str, reason: &str, index: usize) -> ParsedLine {
    ParsedLine::Rejected(Rejected {
        raw: raw.into(),
        reason: reason.into(),
        index,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::types::{Element, ElementTable, ParsedLine};

    fn cmd(line: &str) -> Command {
        match parse_line(line, Some(1280), Some(800), 0, None).unwrap() {
            ParsedLine::Command(c) => c,
            ParsedLine::Rejected(r) => panic!("rejected: {}", r.reason),
        }
    }

    #[test]
    fn parses_basic_verbs() {
        let c = cmd("click 10, 20 right x2");
        assert_eq!(c.verb, "click");
        assert_eq!(c.args["x"], 10);
        assert_eq!(c.args["button"], "right");
        assert_eq!(c.args["count"], 2);
        let c = cmd("double 5 6");
        assert_eq!(c.verb, "double");
        let c = cmd("drag 1 2 3 4");
        assert_eq!(c.args["from"], serde_json::json!([1, 2]));
        let c = cmd("scroll 10 20 0 -5");
        assert_eq!(c.args["dy"], -5);
        let c = cmd("wait 500");
        assert_eq!(c.args["ms"], 500);
        let c = cmd("inspect 1 2 100 200");
        assert_eq!(c.args["w"], 100);
        let c = cmd("copy 1 2 100 200");
        assert_eq!(c.verb, "copy");
        let c = cmd("press cmd+shift+a");
        assert_eq!(c.args["combo"], "cmd+shift+a");
        let c = cmd("type \"hello\\nworld\"");
        assert_eq!(c.args["text"], "hello\nworld");
        let c = cmd("say \"done\"");
        assert_eq!(c.verb, "say");
    }

    #[test]
    fn aliases_and_prose_and_rejections() {
        assert_eq!(cmd("doubleclick 1 2").verb, "double");
        assert_eq!(cmd("sleep 10").verb, "wait");
        assert_eq!(cmd("hover 3 4").verb, "move");
        assert!(parse_line("Move the mouse to the file", Some(1280), Some(800), 0, None).is_none());
        match parse_line("wait 50000", Some(1280), Some(800), 0, None).unwrap() {
            ParsedLine::Rejected(r) => assert!(r.reason.contains("wait")),
            _ => panic!("expected reject"),
        }
        match parse_line("click 2000 10", Some(1280), Some(800), 0, None).unwrap() {
            ParsedLine::Rejected(_) => {}
            _ => panic!("expected bounds reject"),
        }
        assert!(parse_line("# a comment", None, None, 0, None).is_none());
        assert!(parse_line("Some prose line", None, None, 0, None).is_none());
    }

    #[test]
    fn element_lines_need_table_and_enabled() {
        let mut table = ElementTable::new();
        table.insert(
            3,
            Element {
                id: 3,
                enabled: true,
                can_type: true,
            },
        );
        table.insert(
            4,
            Element {
                id: 4,
                enabled: false,
                can_type: false,
            },
        );
        let c = match parse_line("press #3", None, None, 0, Some(&table)).unwrap() {
            ParsedLine::Command(c) => c,
            _ => panic!(),
        };
        assert_eq!(c.verb, "el_press");
        assert_eq!(c.args["el"], 3);
        let t = match parse_line("type #3 \"hi\"", None, None, 0, Some(&table)).unwrap() {
            ParsedLine::Command(c) => c,
            _ => panic!(),
        };
        assert_eq!(t.verb, "el_type");
        assert_eq!(t.args["text"], "hi");
        assert!(matches!(
            parse_line("press #9", None, None, 0, Some(&table)).unwrap(),
            ParsedLine::Rejected(_)
        ));
        assert!(matches!(
            parse_line("click #4", None, None, 0, Some(&table)).unwrap(),
            ParsedLine::Rejected(_)
        ));
        assert!(matches!(
            parse_line("press #3", None, None, 0, None).unwrap(),
            ParsedLine::Rejected(_)
        ));
    }

    #[test]
    fn draw_verbs_and_point() {
        let c = cmd("point 12 34 \"btn\"");
        assert_eq!(c.verb, "point_at");
        assert_eq!(c.args["label"], "btn");
        let c = cmd("ink box 1 2 3 4");
        assert_eq!(c.verb, "box");
        assert_eq!(c.args["w"], 3);
        let c = cmd("clear");
        assert_eq!(c.verb, "clear");
        let c = cmd("answer \"hello\"");
        assert_eq!(c.verb, "answer");
        let c = cmd("circle 10 20 30");
        assert_eq!(c.args["r"], 30);
    }
}
