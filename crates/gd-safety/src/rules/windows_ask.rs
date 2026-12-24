//! Windows Defender changes that ask (`WINDOWS_ASK_TEXT`).

use super::reader::{is_combining_mark, is_invisible};
use super::text::{contains_word, is_line_break};

fn marks_removed(text: &str) -> String {
    text.chars()
        .filter(|c| !is_invisible(*c) && !is_combining_mark(*c))
        .collect()
}

fn caret_removed(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '^' {
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            if !prev.is_some_and(|p| matches!(p, '"' | '\'' | '/')) {
                i += 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn segment_has_word(seg: &str, word: &str) -> bool {
    contains_word(seg, word)
}

fn segment_mentions_service(seg: &str, service: &str) -> bool {
    segment_has_word(seg, service)
}

fn ask_segment(seg: &str) -> bool {
    if seg.contains("set-mppreference")
        || seg.contains("add-mppreference")
        || seg.contains("msft_mppreference")
    {
        return true;
    }
    let defender = seg.contains("windows") && seg.contains("defender");
    if defender
        && (segment_has_word(seg, "reg")
            || segment_has_word(seg, "reg.exe")
            || segment_has_word(seg, "set-itemproperty")
            || segment_has_word(seg, "new-itemproperty"))
    {
        return true;
    }
    let windefend = segment_mentions_service(seg, "windefend");
    if windefend {
        if segment_has_word(seg, "stop-service")
            || segment_has_word(seg, "set-service")
            || segment_has_word(seg, "suspend-service")
            || segment_has_word(seg, "net")
            || segment_has_word(seg, "net.exe")
        {
            return true;
        }
        if (segment_has_word(seg, "sc") || segment_has_word(seg, "sc.exe"))
            && (segment_has_word(seg, "stop")
                || segment_has_word(seg, "config")
                || segment_has_word(seg, "delete"))
        {
            return true;
        }
    }
    false
}

fn ask_reading(low: &str) -> bool {
    let mut start = 0;
    for (idx, ch) in low.char_indices() {
        if is_line_break(ch) || matches!(ch, ';' | '&' | '|') {
            if ask_segment(&low[start..idx]) {
                return true;
            }
            start = idx + ch.len_utf8();
        }
    }
    ask_segment(&low[start..])
}

pub fn windows_asks(text: &str) -> bool {
    let mut readings = vec![text.to_string()];
    let removed = marks_removed(text);
    if removed != text {
        readings.push(removed);
    }
    let mut all = Vec::new();
    for reading in readings {
        all.push(reading.clone());
        if reading.contains('^') {
            let caret = caret_removed(&reading);
            if caret != reading {
                all.push(caret);
            }
        }
    }
    all.iter().any(|r| ask_reading(&r.to_lowercase()))
}
