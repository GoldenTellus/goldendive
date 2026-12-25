//! Bounded response reading, transcript parsing and sanitized error text for
//! OpenAI-compatible STT responses.

use std::io::Read;

use serde_json::Value;

const MAX_STATUS_MESSAGE_CHARS: usize = 200;

/// Read at most `max_bytes` from `reader`; the bool is true when the stream
/// produced more bytes than the cap (one extra byte is probed then discarded).
pub(crate) fn read_capped(
    reader: &mut impl Read,
    max_bytes: usize,
) -> Result<(Vec<u8>, bool), String> {
    let probe = max_bytes.saturating_add(1);
    let mut buf = Vec::new();
    reader
        .take(probe as u64)
        .read_to_end(&mut buf)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::TimedOut {
                "stt response timed out".to_string()
            } else {
                "failed to read stt response".to_string()
            }
        })?;
    if buf.len() > max_bytes {
        buf.truncate(max_bytes);
        Ok((buf, true))
    } else {
        Ok((buf, false))
    }
}

/// Parse a 2xx JSON body of the form `{"text": "..."}` and trim whitespace.
pub(crate) fn parse_transcript(body: &[u8]) -> Result<String, String> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| "malformed stt response: invalid JSON".to_string())?;
    let text = value
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| "malformed stt response: missing text field".to_string())?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("stt returned an empty transcript".into());
    }
    Ok(trimmed.to_string())
}

/// Remove secrets/control characters from a short message and bound its length.
pub(crate) fn sanitize_message(raw: &str, secret: &str) -> String {
    let redacted = if secret.is_empty() {
        raw.to_string()
    } else {
        raw.replace(secret, "[redacted]")
    };
    redacted
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_STATUS_MESSAGE_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Build a bounded, sanitized error string for a non-2xx response.
pub(crate) fn status_error(status: u16, body: &[u8], secret: &str) -> String {
    let raw = String::from_utf8_lossy(body);
    let message = sanitize_message(&raw, secret);
    if message.is_empty() {
        format!("stt request failed: HTTP {status}")
    } else {
        format!("stt request failed: HTTP {status}: {message}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_transcript_trims_and_rejects_bad_bodies() {
        assert_eq!(
            parse_transcript(br#"{"text":"  hello world \n"}"#).unwrap(),
            "hello world"
        );
        for bad in [
            &b"not json"[..],
            br#"{"text": 5}"#,
            br#"{"text": "   "}"#,
            br#"{}"#,
        ] {
            assert!(parse_transcript(bad).is_err());
        }
    }

    #[test]
    fn read_capped_and_status_error_redact_and_bound() {
        let data = [b'a'; 16];
        let (buf, truncated) = read_capped(&mut &data[..], 8).unwrap();
        assert_eq!(buf.len(), 8);
        assert!(truncated);
        let (buf, truncated) = read_capped(&mut &data[..8], 8).unwrap();
        assert_eq!(buf.len(), 8);
        assert!(!truncated);

        let long = format!("bad key sk-secret {}", "x".repeat(500));
        let message = status_error(401, long.as_bytes(), "sk-secret");
        assert!(message.starts_with("stt request failed: HTTP 401: bad key [redacted]"));
        assert!(!message.contains("sk-secret"));
        assert!(message.chars().count() < 260);
        assert_eq!(status_error(500, b"", "sk"), "stt request failed: HTTP 500");
    }
}
