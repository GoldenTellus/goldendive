//! `--yes-live` / `--no-confirm` / `--confirmations off` flag detection.

use super::text::{is_word_char, LINE_BREAKS};

fn starts_with_flag(args: &str, flag: &str) -> bool {
    let mut from = 0;
    while let Some(rel) = args[from..].find(flag) {
        let pos = from + rel;
        let before_ok = pos == 0
            || args[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace() || LINE_BREAKS.contains(&c));
        let after = &args[pos + flag.len()..];
        let after_ok = flag != "--confirm" || !after.starts_with("ations");
        if before_ok && after_ok {
            return true;
        }
        from = pos + flag.len();
        if from >= args.len() {
            break;
        }
    }
    false
}

fn confirm_value(args: &str, flag: &str, value: &str) -> bool {
    let mut from = 0;
    while let Some(rel) = args[from..].find(flag) {
        let pos = from + rel;
        let before_ok = pos == 0
            || args[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace() || LINE_BREAKS.contains(&c));
        if before_ok {
            let mut rest = args[pos + flag.len()..].trim_start();
            if let Some(stripped) = rest.strip_prefix('=') {
                rest = stripped.trim_start();
            }
            rest = rest.trim_start_matches(['\'', '"']);
            let lower = rest.to_ascii_lowercase();
            if let Some(after) = lower.strip_prefix(value) {
                if !after.chars().next().is_some_and(is_word_char) {
                    return true;
                }
            }
        }
        from = pos + flag.len();
        if from >= args.len() {
            break;
        }
    }
    false
}

pub(super) fn checks_off(args: &str) -> bool {
    let lower = args.to_ascii_lowercase();
    starts_with_flag(&lower, "--y")
        || starts_with_flag(&lower, "--no-c")
        || confirm_value(&lower, "--confirmations", "off")
        || confirm_value(&lower, "--confirm", "yes")
}
