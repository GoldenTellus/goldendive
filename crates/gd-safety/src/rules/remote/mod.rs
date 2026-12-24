//! Fetch-and-run shell patterns (`curl x | sh`, substitutions, interpreters).

mod interp;
mod pipe;
mod subst;
mod target;

use super::text::{find_word, is_line_break};

fn find_all_words(text: &str, word: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut from = 0;
    while from < text.len() {
        let Some(rel) = find_word(&text[from..], word) else {
            break;
        };
        let pos = from + rel;
        out.push(pos);
        from = pos + word.len();
    }
    out
}

fn remote_line(line: &str) -> bool {
    let fetches = find_all_words(line, "curl");
    let wgets = find_all_words(line, "wget");
    let mut all = fetches;
    all.extend(wgets);
    all.sort_unstable();
    for fetch in all {
        let fetch_end = fetch + 4;
        let mut from = fetch_end;
        while let Some(rel) = line[from..].find('|') {
            let pipe = from + rel;
            if pipe::pipe_chain(line, fetch_end, pipe) {
                return true;
            }
            from = pipe + 1;
            if from >= line.len() {
                break;
            }
        }
        if pipe::process_sub_after(line, fetch_end) {
            return true;
        }
        if subst::substitution_before(line, fetch) {
            return true;
        }
    }
    false
}

pub fn remote_script_denies(text: &str) -> bool {
    let low = text.to_lowercase();
    // Split on any line break so prose/table lines do not join a pipe.
    let mut start = 0;
    for (idx, ch) in low.char_indices() {
        if is_line_break(ch) {
            if remote_line(&low[start..idx]) {
                return true;
            }
            start = idx + ch.len_utf8();
        }
    }
    remote_line(&low[start..])
}
