//! Conservative version normalization and comparison for update manifests.
#![forbid(unsafe_code)]

/// Compare dot-separated numeric versions; returns `Some(remote > current)`.
pub fn version_is_newer(current: &str, remote: &str) -> Option<bool> {
    let mut left = parse_version(current)?;
    let mut right = parse_version(remote)?;
    let len = left.len().max(right.len());
    left.resize(len, 0);
    right.resize(len, 0);
    Some(right > left)
}

/// Parse an optional `v` prefix plus dot-separated components (`0.1.0-beta`).
fn parse_version(text: &str) -> Option<Vec<u64>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for piece in trimmed.trim_start_matches('v').split('.') {
        let core = piece.split(['-', '+']).next().unwrap_or(piece);
        if core.is_empty() || !core.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        parts.push(core.parse::<u64>().ok()?);
    }
    Some(parts)
}

/// Bound and whitelist a manifest version string (also used for file names).
pub fn valid_version(text: &str) -> bool {
    if text.is_empty() || text.len() > 64 {
        return false;
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_'))
    {
        return false;
    }
    // The string must also be comparable as a version.
    version_is_newer(text, text).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_is_conservative() {
        assert_eq!(version_is_newer("0.1.0", "0.2.0"), Some(true));
        assert_eq!(version_is_newer("0.1.0", "0.1.0"), Some(false));
        assert_eq!(version_is_newer("1.0.0", "0.9.9"), Some(false));
        assert_eq!(version_is_newer("0.1.0", "0.1.0.1"), Some(true));
        assert_eq!(version_is_newer("0.1.0", "v0.2.0"), Some(true));
        assert_eq!(version_is_newer("bad", "0.2.0"), None);
    }

    #[test]
    fn valid_version_rejects_traversal_and_junk() {
        for ok in ["0.2.0", "v1.0.0", "0.2.0-beta.1"] {
            assert!(valid_version(ok), "{ok}");
        }
        for bad in ["", "../x", "1/2", "1.0 beta", "1..2", "abc", "1.0.0;rm"] {
            assert!(!valid_version(bad), "{bad}");
        }
    }
}
