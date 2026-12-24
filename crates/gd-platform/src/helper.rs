use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::paths::{PlatformKind, StatePaths};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformError {
    Io(String),
    Protocol(String),
    Auth(String),
    Timeout,
}

impl PlatformError {
    pub fn code(&self) -> &'static str {
        match self {
            PlatformError::Io(_) => "io",
            PlatformError::Protocol(_) => "protocol",
            PlatformError::Auth(_) => "auth_failed",
            PlatformError::Timeout => "timeout",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HelperRequest {
    pub id: u64,
    pub op: String,
    pub args: Map<String, Value>,
}

impl HelperRequest {
    pub fn new(id: u64, op: impl Into<String>) -> Self {
        Self {
            id,
            op: op.into(),
            args: Map::new(),
        }
    }
    pub fn with_arg(mut self, key: impl Into<String>, value: Value) -> Self {
        self.args.insert(key.into(), value);
        self
    }
    pub fn to_line(&self) -> String {
        let mut out = self.args.clone();
        out.insert("id".into(), Value::from(self.id));
        out.insert("op".into(), Value::String(self.op.clone()));
        serde_json::to_string(&Value::Object(out)).unwrap_or_else(|_| "{}".into())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HelperReply {
    pub id: u64,
    pub ok: bool,
    pub code: Option<String>,
    pub error: Option<String>,
    pub payload: Map<String, Value>,
}

pub fn parse_reply_line(line: &str) -> Result<HelperReply, PlatformError> {
    let value: Value = serde_json::from_str(line)
        .map_err(|e| PlatformError::Protocol(format!("malformed helper reply: {e}")))?;
    let obj = value
        .as_object()
        .ok_or_else(|| PlatformError::Protocol("helper reply is not an object".into()))?;
    let id = obj
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| PlatformError::Protocol("helper reply missing numeric id".into()))?;
    let ok = obj
        .get("ok")
        .and_then(Value::as_bool)
        .ok_or_else(|| PlatformError::Protocol("helper reply missing bool ok".into()))?;
    let code = obj.get("code").and_then(Value::as_str).map(str::to_owned);
    let error = obj.get("error").and_then(Value::as_str).map(str::to_owned);
    let payload = obj
        .iter()
        .filter(|(k, _)| !matches!(k.as_str(), "id" | "ok" | "code" | "error"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Ok(HelperReply {
        id,
        ok,
        code,
        error,
        payload,
    })
}

/// Candidate helper executables in priority order (explicit app dir, /Applications, workspace build).
pub fn helper_candidates(
    home: &Path,
    platform: PlatformKind,
    app_dir: Option<&Path>,
) -> Vec<PathBuf> {
    if platform != PlatformKind::Macos {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(dir) = app_dir {
        out.push(dir.join("Contents/Helpers/GoldendiveNative.app/Contents/MacOS/GoldendiveNative"));
    }
    out.push(home.join("Applications/Goldendive.app/Contents/Helpers/GoldendiveNative.app/Contents/MacOS/GoldendiveNative"));
    out.push(PathBuf::from("/Applications/Goldendive.app/Contents/Helpers/GoldendiveNative.app/Contents/MacOS/GoldendiveNative"));
    out.push(PathBuf::from(
        "native/build/GoldendiveNative.app/Contents/MacOS/GoldendiveNative",
    ));
    out
}

/// Convenience: resolve helper socket from platform state paths.
pub fn helper_socket(home: &Path, platform: PlatformKind) -> PathBuf {
    StatePaths::for_home(home, platform).helper_socket
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn request_and_reply_roundtrip() {
        let req = HelperRequest::new(7, "ax").with_arg("app", json!("Safari"));
        let line = req.to_line();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], 7);
        assert_eq!(v["op"], "ax");
        assert_eq!(v["app"], "Safari");
        let reply = parse_reply_line(r#"{"id":7,"ok":true,"text":"0 window"}"#).unwrap();
        assert_eq!(reply.id, 7);
        assert!(reply.ok);
        assert_eq!(reply.payload["text"], "0 window");
        let err = parse_reply_line(
            r#"{"id":8,"ok":false,"code":"needs_focus","error":"needs-focus: x"}"#,
        )
        .unwrap();
        assert!(!err.ok);
        assert_eq!(err.code.as_deref(), Some("needs_focus"));
        assert_eq!(err.error.as_deref(), Some("needs-focus: x"));
    }

    #[test]
    fn malformed_reply_is_protocol_error() {
        let e = parse_reply_line("not json").unwrap_err();
        assert_eq!(e.code(), "protocol");
        let e = parse_reply_line(r#"{"ok":true}"#).unwrap_err();
        assert_eq!(e.code(), "protocol");
    }

    #[test]
    fn helper_candidates_are_macos_only_and_ordered() {
        let home = Path::new("/Users/alice");
        let app = Path::new("/Applications/Goldendive.app");
        let list = helper_candidates(home, PlatformKind::Macos, Some(app));
        assert_eq!(list.len(), 4);
        assert!(list[0]
            .to_string_lossy()
            .contains("Contents/Helpers/GoldendiveNative.app"));
        assert!(helper_candidates(home, PlatformKind::Windows, Some(app)).is_empty());
    }
}
