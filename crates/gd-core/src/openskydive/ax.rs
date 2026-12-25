//! AX line parsing and element lookup for OpenSkydive string element targets.
//!
//! Source: OpenSkydive@d4d9796d `src/executor/axframe.js` (`parseAxLine`) and
//! `src/stepargs.js` (`axElements`, `findElement`). License: MIT. Rewritten in Rust for
//! `gd-core`; ambiguous or missing names fail with the candidates instead of guessing.

use std::collections::HashMap;

const ROLE_NOUNS: &[&str] = &[
    "button",
    "area",
    "group",
    "window",
    "bar",
    "field",
    "text",
    "menu",
    "item",
    "image",
    "checkbox",
    "slider",
    "tab",
    "link",
    "cell",
    "row",
    "table",
    "list",
    "outline",
    "toolbar",
    "splitter",
    "container",
    "popover",
    "sheet",
    "dialog",
    "heading",
    "label",
    "switch",
    "stepper",
    "indicator",
    "edit",
    "pane",
    "document",
    "hyperlink",
    "custom",
    "separator",
    "spinner",
    "thumb",
    "tree",
    "box",
    "tip",
    "zoom",
    "calendar",
    "grid",
    "header",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxElement {
    pub index: u32,
    pub id: Option<String>,
    pub text: Option<String>,
    pub label: String,
}

fn attr(part: &str) -> Option<(&'static str, String)> {
    for key in ["Description", "ID", "Value", "Help"] {
        let needle = format!("{key}: ");
        if let Some(pos) = part.find(&needle) {
            return Some((key, part[pos + needle.len()..].to_string()));
        }
    }
    None
}

fn parse_ax_line(line: &str) -> (Option<String>, Option<String>, String) {
    let trimmed = line.trim_start();
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    let body = if digits > 0 {
        trimmed[digits..].trim_start()
    } else {
        trimmed
    };
    let mut parts = body.split(", ");
    let head = parts.next().unwrap_or("");
    let mut attrs: HashMap<&'static str, String> = HashMap::new();
    for part in std::iter::once(head).chain(parts) {
        if let Some((key, value)) = attr(part) {
            attrs.insert(key, value);
        }
    }
    let without_parens: String = {
        let mut out = String::new();
        let mut depth = 0usize;
        for ch in head.chars() {
            match ch {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ if depth == 0 => out.push(ch),
                _ => {}
            }
        }
        out
    };
    let words: Vec<&str> = without_parens
        .split(' ')
        .filter(|w| !w.is_empty() && !w.contains(':'))
        .collect();
    let mut end = words.iter().position(|w| ROLE_NOUNS.contains(w));
    if let Some(pos) = end {
        if words
            .get(pos + 1)
            .is_some_and(|next| ROLE_NOUNS.contains(next))
            && words.len() > pos + 2
        {
            end = Some(pos + 1);
        }
    }
    let title = if head.contains(':') || end.is_none() {
        String::new()
    } else {
        words[end.map(|i| i + 1).unwrap_or(words.len())..].join(" ")
    };
    let text = attrs
        .get("Description")
        .cloned()
        .or_else(|| (!title.is_empty()).then_some(title))
        .filter(|t| !t.is_empty());
    let id = attrs.get("ID").cloned().filter(|v| !v.is_empty());
    let label = text
        .clone()
        .or_else(|| id.clone())
        .unwrap_or_else(|| words.join(" "));
    (id, text, label)
}

/// List each AX line that starts with an index.
pub fn ax_elements(dump: &str) -> Vec<AxElement> {
    let mut out = Vec::new();
    for line in dump.lines() {
        let trimmed = line.trim_start();
        let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            continue;
        }
        let rest = &trimmed[digits.len()..];
        if !rest.starts_with(char::is_whitespace) || rest.trim().is_empty() {
            continue;
        }
        let Ok(index) = digits.parse::<u32>() else {
            continue;
        };
        let (id, text, label) = parse_ax_line(line);
        out.push(AxElement {
            index,
            id,
            text,
            label,
        });
    }
    out
}

fn listed(els: &[&AxElement]) -> String {
    let mut out: Vec<String> = els
        .iter()
        .take(6)
        .map(|e| format!("{} ({})", e.index, e.label))
        .collect();
    if els.len() > 6 {
        out.push("…".into());
    }
    out.join(", ")
}

/// Resolve an exact ID, then exact text/name, then a numeric index (upstream `findElement`).
pub fn find_element(dump: &str, target: &str) -> Result<u32, String> {
    let want = target.trim();
    let els = ax_elements(dump);
    let by_id: Vec<&AxElement> = els
        .iter()
        .filter(|e| e.id.as_deref() == Some(want))
        .collect();
    if by_id.len() == 1 {
        return Ok(by_id[0].index);
    }
    if by_id.len() > 1 {
        return Err(format!(
            "element target \"{want}\" is the ID of {} elements: {}; click one by its index",
            by_id.len(),
            listed(&by_id)
        ));
    }
    let by_name: Vec<&AxElement> = els
        .iter()
        .filter(|e| e.text.as_deref() == Some(want))
        .collect();
    if by_name.len() == 1 {
        return Ok(by_name[0].index);
    }
    if by_name.len() > 1 {
        return Err(format!(
            "element target \"{want}\" names {} elements: {}; click one by its index",
            by_name.len(),
            listed(&by_name)
        ));
    }
    if want.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(index) = want.parse::<u32>() {
            if els.iter().any(|e| e.index == index) {
                return Ok(index);
            }
        }
    }
    Err(format!(
        "no element \"{want}\" in the app's tree: give the number that starts the element's line (its index), its exact ID or name, or [x, y]"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALC: &str = "Window: \"Calculator\", App: calculatorapp.exe.\n0 window Calculator\n\t10 text Display is 0, ID: CalculatorResults, Secondary Actions: Invoke\n\t\t28 button Multiply by, ID: multiplyButton, Secondary Actions: Invoke\n\t\t31 button Equals, ID: equalButton, Secondary Actions: Invoke\n\t\t34 button One, ID: num1Button, Secondary Actions: Invoke\n\t\t35 button Two, ID: num2Button, Secondary Actions: Invoke";
    const BOARD: &str = "Window: \"Board 1\", App: board1.exe.\n0 window Board 1\n\t1 text Board 1, ID: 792980\n\t2 text 0 / 16, ID: 530844\n\t3 button 1, ID: 3020292, Secondary Actions: Invoke\n\t4 button 2, ID: 596418, Secondary Actions: Invoke\n\t5 button 3, ID: 924132, Secondary Actions: Invoke";
    const MAC: &str = "0 standard window Calculator\n\t17 button Description: 5, ID: Five\n\t18 button Description: 5, ID: FiveAgain";

    #[test]
    fn elements_and_lookup_match_upstream() {
        let els = ax_elements(CALC);
        assert_eq!(els.len(), 6);
        let one = els.iter().find(|e| e.index == 34).expect("One element");
        assert_eq!(one.id.as_deref(), Some("num1Button"));
        assert_eq!(one.text.as_deref(), Some("One"));
        assert_eq!(find_element(CALC, "num1Button"), Ok(34));
        assert_eq!(find_element(CALC, "Equals"), Ok(31));
        assert_eq!(find_element(BOARD, "3020292"), Ok(3));
        assert_eq!(find_element(BOARD, "1"), Ok(3));
        assert_eq!(find_element(BOARD, "5"), Ok(5));
        assert_eq!(find_element(CALC, " 35 "), Ok(35));
        assert_eq!(find_element(MAC, "Five"), Ok(17));
        assert!(find_element(MAC, "5")
            .unwrap_err()
            .contains("names 2 elements"));
        assert!(find_element(CALC, "num9Button")
            .unwrap_err()
            .contains("no element"));
        assert!(find_element(BOARD, "99")
            .unwrap_err()
            .contains("no element"));
    }
}
