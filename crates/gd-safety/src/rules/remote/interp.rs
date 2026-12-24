//! Interpreter target detection (`python3 -c ...`, `pwsh -NoProfile -`).

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Interp {
    Python,
    Perl,
    Ruby,
    Node,
    Php,
    Osascript,
    PowerShell,
}

pub(super) fn base_token(token: &str) -> String {
    let t = token.trim_matches(|c: char| {
        matches!(c, '\'' | '"' | ')' | '(' | ';' | '&' | '|' | '`' | ',') || c.is_whitespace()
    });
    let base = t.rsplit(['/', '\\']).next().unwrap_or(t);
    base.trim_matches(|c| c == '\'' || c == '"')
        .to_ascii_lowercase()
}

pub(super) fn is_stdin_marker(token: &str) -> bool {
    matches!(
        base_token(token).as_str(),
        "-" | "/dev/stdin" | "/dev/fd/0" | "/proc/self/fd/0"
    )
}

pub(super) fn interp_kind(token: &str) -> Option<Interp> {
    let base = base_token(token);
    let base = base.strip_suffix(".exe").unwrap_or(&base);
    if base
        .strip_prefix("python")
        .is_some_and(|r| r.chars().all(|c| c.is_ascii_digit() || c == '.'))
        || base == "py"
    {
        return Some(Interp::Python);
    }
    if base
        .strip_prefix("perl")
        .is_some_and(|r| r.chars().all(|c| c.is_ascii_digit() || c == '.'))
    {
        return Some(Interp::Perl);
    }
    if base == "ruby" {
        return Some(Interp::Ruby);
    }
    if base == "node" || base == "nodejs" {
        return Some(Interp::Node);
    }
    if base
        .strip_prefix("php")
        .is_some_and(|r| r.chars().all(|c| c.is_ascii_digit() || c == '.'))
    {
        return Some(Interp::Php);
    }
    if base == "osascript" {
        return Some(Interp::Osascript);
    }
    if base == "pwsh" || base == "powershell" {
        return Some(Interp::PowerShell);
    }
    None
}

fn ps_inline_flag(name: &str) -> bool {
    matches!(
        name,
        "c" | "command" | "commandwithargs" | "cwa" | "e" | "ec" | "encodedcommand" | "f" | "file"
    )
}

fn ps_valued_switch(name: &str) -> bool {
    matches!(
        name,
        "w" | "windowstyle"
            | "ex"
            | "executionpolicy"
            | "ep"
            | "v"
            | "version"
            | "o"
            | "outputformat"
            | "of"
            | "in"
            | "inputformat"
            | "if"
            | "conf"
            | "configurationname"
            | "psc"
            | "psconsolefile"
            | "settings"
            | "settingsfile"
            | "custom"
            | "customsettings"
            | "ea"
            | "erroraction"
            | "args"
            | "argumentlist"
    )
}

fn switch_name(token: &str) -> Option<String> {
    let t = token.trim_start_matches(['-', '/', '–', '—', '―', '\'', '"']);
    if t.is_empty() {
        return Some(String::new());
    }
    let name = t.split([':', '=']).next().unwrap_or(t).to_ascii_lowercase();
    Some(name)
}

pub(super) fn interp_reads_stdin(rest: &[String], kind: Interp) -> bool {
    let mut i = 0;
    while i < rest.len() {
        let token = &rest[i];
        if is_stdin_marker(token) {
            return true;
        }
        if !token.starts_with(['-', '/', '–', '—', '―']) {
            return false;
        }
        if kind == Interp::PowerShell {
            let name = switch_name(token).unwrap_or_default();
            if ps_inline_flag(&name) {
                return false;
            }
            let inline_value = token.contains(':') || token.contains('=');
            if !inline_value
                && ps_valued_switch(&name)
                && rest
                    .get(i + 1)
                    .is_some_and(|n| !n.starts_with(['-', '/', '–', '—', '―']))
            {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        let stripped = token.trim_start_matches('-');
        if stripped.is_empty() {
            return true;
        }
        if token.starts_with("--") {
            if matches!(stripped, "eval" | "print" | "command") {
                return false;
            }
            i += 1;
            continue;
        }
        if token.starts_with('/') || token.starts_with(['–', '—', '―']) {
            i += 1;
            continue;
        }
        if stripped
            .chars()
            .any(|c| matches!(c, 'c' | 'e' | 'm' | 'r' | 'p'))
        {
            return false;
        }
        i += 1;
    }
    true
}
