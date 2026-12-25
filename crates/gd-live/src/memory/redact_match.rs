//! Keyword/bearer value matching for [`super::redact::MemoryRedactor`].

use super::redact::REDACTION_MARK;
use super::redact_scan::{
    equals_word_ci, match_separator_word, matches_keyword, matches_word_ci, skip_ws,
    value_token_end,
};

pub(super) fn try_bearer(chars: &[char], i: usize, out: &mut String) -> Option<usize> {
    if !matches_word_ci(chars, i, "bearer") {
        return None;
    }
    let ws = skip_ws(chars, i + 6);
    if ws == i + 6 {
        return None;
    }
    out.extend(chars[i..ws].iter());
    let end = value_token_end(chars, ws);
    if end > ws {
        out.push_str(REDACTION_MARK);
        Some(end)
    } else {
        Some(ws)
    }
}

pub(super) fn try_keyword(
    keywords: &[Vec<char>],
    chars: &[char],
    i: usize,
    boundary: bool,
    out: &mut String,
) -> Option<usize> {
    for keyword in keywords {
        if keyword[0].is_ascii() && !boundary {
            continue;
        }
        if !matches_keyword(chars, i, keyword) {
            continue;
        }
        let j = i + keyword.len();
        let ws = skip_ws(chars, j);
        let sep_end = ['=', ':', '：']
            .contains(chars.get(ws).unwrap_or(&'\0'))
            .then_some(ws + 1)
            .or_else(|| match_separator_word(chars, ws).map(|n| ws + n));
        let value_start = if let Some(after_sep) = sep_end {
            Some(skip_ws(chars, after_sep))
        } else if ws > j {
            Some(ws)
        } else {
            None
        };
        if let Some(vs) = value_start {
            let mut end = value_token_end(chars, vs);
            if end > vs {
                if equals_word_ci(chars, vs, end, "bearer") {
                    let ws2 = skip_ws(chars, end);
                    let next_end = value_token_end(chars, ws2);
                    if next_end > ws2 {
                        end = next_end;
                    }
                }
                out.extend(chars[i..vs].iter());
                out.push_str(REDACTION_MARK);
                return Some(end);
            }
        }
        out.extend(chars[i..j].iter());
        return Some(j);
    }
    None
}
