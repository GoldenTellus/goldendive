//! Ustar header parsing and path-safety checks for update payload archives.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use crate::CliError;

pub(super) const BLOCK: usize = 512;
const MAX_NAME_BYTES: usize = 1024;

pub(super) fn verify_header(header: &[u8; BLOCK]) -> Result<(), CliError> {
    let magic = &header[257..263];
    if magic != b"ustar\0" && magic != b"ustar " {
        return Err(CliError::Io("artifact is not a ustar tar archive".into()));
    }
    let stored = parse_octal(&header[148..156])?;
    let sum: u64 = header
        .iter()
        .enumerate()
        .map(|(i, &b)| {
            if (148..156).contains(&i) {
                0x20u64
            } else {
                b as u64
            }
        })
        .sum();
    if sum != stored {
        return Err(CliError::Io("artifact tar header checksum mismatch".into()));
    }
    Ok(())
}

pub(super) fn parse_name(header: &[u8; BLOCK]) -> Result<String, CliError> {
    let name = field_text(&header[0..100])?;
    let prefix = field_text(&header[345..500])?;
    let combined = if prefix.is_empty() {
        name
    } else {
        format!("{prefix}/{name}")
    };
    let trimmed = combined.trim_end_matches('/').to_string();
    if trimmed.is_empty() || trimmed.len() > MAX_NAME_BYTES {
        return Err(CliError::Io("artifact entry name is invalid".into()));
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || c == '\\' || c == ':')
    {
        return Err(CliError::Io("artifact entry name is unsafe".into()));
    }
    if trimmed.starts_with('/') {
        return Err(CliError::Io("artifact entry path must be relative".into()));
    }
    for component in trimmed.split('/') {
        if component.is_empty() || component == "." || component == ".." {
            return Err(CliError::Io("artifact entry path is unsafe".into()));
        }
    }
    Ok(trimmed)
}

fn field_text(field: &[u8]) -> Result<String, CliError> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8(field[..end].to_vec())
        .map(|s| s.trim_end_matches(' ').to_string())
        .map_err(|_| CliError::Io("artifact entry name is not UTF-8".into()))
}

pub(super) fn parse_octal(field: &[u8]) -> Result<u64, CliError> {
    let text: Vec<u8> = field
        .iter()
        .copied()
        .skip_while(|&b| b == b' ' || b == 0)
        .take_while(|&b| b != 0 && b != b' ')
        .collect();
    if text.is_empty() {
        return Ok(0);
    }
    if !text.iter().all(|&b| (b'0'..=b'7').contains(&b)) {
        return Err(CliError::Io("artifact tar field is not octal".into()));
    }
    let mut value = 0u64;
    for byte in text {
        value = value
            .checked_mul(8)
            .and_then(|v| v.checked_add((byte - b'0') as u64))
            .ok_or_else(|| CliError::Io("artifact tar field overflow".into()))?;
    }
    Ok(value)
}

pub(super) fn safe_join(dest: &Path, name: &str) -> Result<PathBuf, CliError> {
    let mut path = dest.to_path_buf();
    for component in name.split('/') {
        path.push(component);
    }
    if !path.starts_with(dest) {
        return Err(CliError::Io("artifact entry escapes payload".into()));
    }
    Ok(path)
}
