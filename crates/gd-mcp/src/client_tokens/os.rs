//! Fail-closed OS randomness and UTC timestamp helpers (no external RNG crate).
use std::time::{SystemTime, UNIX_EPOCH};

use super::store::TokenError;

/// Hex-encode bytes as lower-case ASCII.
pub fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Fill `out` with cryptographically random bytes from the OS. Never falls
/// back to a weak source: any unavailable/failed source returns an error.
pub fn secure_random(out: &mut [u8]) -> Result<(), TokenError> {
    if out.is_empty() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::io::Read;
        let mut file = std::fs::File::open("/dev/urandom").map_err(|error| {
            TokenError::RandomUnavailable(format!("cannot open /dev/urandom: {}", error.kind()))
        })?;
        file.read_exact(out).map_err(|error| {
            TokenError::RandomUnavailable(format!("cannot read /dev/urandom: {}", error.kind()))
        })?;
        Ok(())
    }
    #[cfg(windows)]
    {
        use std::process::Command;
        let script = format!(
            "$b=New-Object byte[] {}; [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); [BitConverter]::ToString($b).Replace('-','')",
            out.len()
        );
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|error| {
                TokenError::RandomUnavailable(format!("cannot run system RNG: {}", error.kind()))
            })?;
        if !output.status.success() {
            return Err(TokenError::RandomUnavailable(
                "system RNG command failed".into(),
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = decode_hex(&clean).ok_or_else(|| {
            TokenError::RandomUnavailable("system RNG returned invalid data".into())
        })?;
        if bytes.len() != out.len() {
            return Err(TokenError::RandomUnavailable(
                "system RNG returned wrong byte count".into(),
            ));
        }
        out.copy_from_slice(&bytes);
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = out;
        Err(TokenError::RandomUnavailable(
            "secure randomness is unavailable on this platform".into(),
        ))
    }
}

/// Decode an even-length lower/upper-case hex string.
pub fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let hi = hex_val(bytes[index])?;
        let lo = hex_val(bytes[index + 1])?;
        out.push((hi << 4) | lo);
        index += 2;
    }
    Some(out)
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Current UTC time as an ISO-8601 string (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn iso8601_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_is_nonzero_and_variable() {
        let mut a = [0u8; 32];
        let mut b = [0u8; 32];
        secure_random(&mut a).unwrap();
        secure_random(&mut b).unwrap();
        assert_ne!(a, b);
        assert!(a.iter().any(|byte| *byte != 0));
    }

    #[test]
    fn iso_time_and_hex_helpers() {
        let stamp = iso8601_now();
        assert_eq!(stamp.len(), 20);
        assert!(stamp.ends_with('Z'));
        assert_eq!(hex_lower(&[0x0f, 0xa0]), "0fa0");
        assert_eq!(decode_hex("0fa0"), Some(vec![0x0f, 0xa0]));
        assert_eq!(decode_hex("abc"), None);
        let (y, m, d) = civil_from_days(0);
        assert_eq!((y, m, d), (1970, 1, 1));
    }
}
