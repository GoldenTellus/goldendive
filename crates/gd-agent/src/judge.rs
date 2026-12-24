#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Done,
    NotDone,
    Unknown,
}

/// Parse a blind judge answer: NOT DONE wins over DONE when both appear.
pub fn parse_verdict(text: &str) -> Verdict {
    let n = text.trim().to_ascii_uppercase();
    if n.contains("NOT DONE") || n.contains("NOT_DONE") || n.contains("NOTDONE") {
        Verdict::NotDone
    } else if n
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| token == "DONE")
    {
        Verdict::Done
    } else {
        Verdict::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_verdicts() {
        assert_eq!(parse_verdict("DONE"), Verdict::Done);
        assert_eq!(parse_verdict("verdict: done"), Verdict::Done);
        assert_eq!(parse_verdict("NOT DONE"), Verdict::NotDone);
        assert_eq!(parse_verdict("NOT DONE. DONE was wrong"), Verdict::NotDone);
        assert_eq!(parse_verdict("unclear"), Verdict::Unknown);
    }
}
