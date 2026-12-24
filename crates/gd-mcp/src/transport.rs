use std::io::{self, BufRead, Write};

use serde_json::Value;

use crate::jsonrpc::{error, RpcError, INVALID_REQUEST, PARSE_ERROR};
use crate::server::McpServer;

/// Maximum JSON-RPC line accepted from a stdio/JSONL transport (1 MiB).
pub const MAX_JSONL_LINE_BYTES: usize = 1024 * 1024;

fn write_json(writer: &mut impl Write, value: &Value) -> io::Result<()> {
    let line = serde_json::to_string(value).map_err(io::Error::other)?;
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// Serve MCP over newline-delimited JSON-RPC (stdio or socket framing).
/// Notifications produce no output; invalid UTF-8/oversized lines produce protocol errors.
pub fn serve_jsonl(
    server: &McpServer<'_>,
    mut reader: impl BufRead,
    mut writer: impl Write,
) -> io::Result<()> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            return Ok(());
        }
        if buf.len() > MAX_JSONL_LINE_BYTES {
            let err = error(
                None,
                &RpcError::new(INVALID_REQUEST, "request line exceeds 1 MiB"),
            );
            write_json(&mut writer, &err)?;
            continue;
        }
        let trimmed = buf.trim_ascii();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(line) = std::str::from_utf8(trimmed) else {
            let err = error(
                None,
                &RpcError::new(PARSE_ERROR, "request is not valid UTF-8"),
            );
            write_json(&mut writer, &err)?;
            continue;
        };
        if let Some(response) = server.handle_line(line) {
            let value: Value = serde_json::from_str(&response)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            write_json(&mut writer, &value)?;
        }
    }
}
