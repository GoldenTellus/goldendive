//! Fetch-and-run shell patterns (`curl x | sh`, substitutions, interpreters).

mod interp;
mod pipe;
mod subst;
mod target;

use super::text::find_word;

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
        if pipe::pipes_deny(line, fetch_end) {
            return true;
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
    // A fetch and its pipe must share a line, but the target after the pipe
    // may follow a line break (`curl x |\nsh`), as upstream DENY_TEXT reads it.
    remote_line(&text.to_lowercase())
}
