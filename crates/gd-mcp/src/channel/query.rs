//! Strict, bounded query-string parsing for channel GET routes.
use std::collections::BTreeMap;

use crate::channel::types::ChannelError;

pub(crate) fn parse_query(query: Option<&str>) -> Result<BTreeMap<String, String>, ChannelError> {
    let mut fields = BTreeMap::new();
    let Some(query) = query else {
        return Ok(fields);
    };
    if query.len() > 2048 {
        return Err(ChannelError::invalid("query: is too long"));
    }
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode(key)?;
        let value = percent_decode(value)?;
        if key.is_empty() {
            return Err(ChannelError::invalid("query: empty field name"));
        }
        if fields.contains_key(&key) {
            return Err(ChannelError::invalid(format!(
                "{}: duplicate field",
                label(&key)
            )));
        }
        fields.insert(key, value);
    }
    Ok(fields)
}

fn percent_decode(input: &str) -> Result<String, ChannelError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(ChannelError::invalid("query: malformed percent escape"));
                }
                let hi = hex(bytes[i + 1])?;
                let lo = hex(bytes[i + 2])?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| ChannelError::invalid("query: must be valid UTF-8"))
}

fn hex(byte: u8) -> Result<u8, ChannelError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(ChannelError::invalid("query: malformed percent escape")),
    }
}

pub(crate) fn label(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).take(32).collect()
}
