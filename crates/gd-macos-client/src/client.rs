use std::collections::{HashMap, VecDeque};

use gd_platform::{parse_reply_line, HelperReply, HelperRequest, PlatformError};
use serde_json::{Map, Value};

use crate::transport::HelperTransport;

/// JSONL helper client. Matches replies by request id; buffers unrelated replies.
pub struct MacosHelperClient<T: HelperTransport> {
    transport: T,
    next_id: u64,
    auth_token: Option<String>,
    pending: HashMap<u64, HelperReply>,
    out_of_order: VecDeque<HelperReply>,
}

impl<T: HelperTransport> MacosHelperClient<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            next_id: 1,
            auth_token: None,
            pending: HashMap::new(),
            out_of_order: VecDeque::new(),
        }
    }
    pub fn with_auth(mut self, token: impl Into<String>) -> Self {
        self.auth_token = Some(token.into());
        self
    }
    pub fn transport(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Send one request and return the matching reply (buffers replies with other ids).
    pub fn call(
        &mut self,
        op: &str,
        mut args: Map<String, Value>,
    ) -> Result<HelperReply, PlatformError> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        if let Some(token) = &self.auth_token {
            args.insert("auth".into(), Value::String(token.clone()));
        }
        let mut request = HelperRequest::new(id, op);
        request.args = args;
        let line = request.to_line();
        self.transport.send_line(&line)?;
        if let Some(reply) = self.pending.remove(&id) {
            return Ok(reply);
        }
        let mut reads = 0usize;
        loop {
            let line = self.transport.recv_line()?;
            let reply = parse_reply_line(line.trim())?;
            if reply.id == id {
                return Ok(reply);
            }
            self.pending.insert(reply.id, reply.clone());
            self.out_of_order.push_back(reply);
            reads += 1;
            if reads > 1024 {
                return Err(PlatformError::Protocol(
                    "too many unrelated helper replies".into(),
                ));
            }
            if let Some(mine) = self.pending.remove(&id) {
                return Ok(mine);
            }
        }
    }

    pub fn health(&mut self) -> Result<HelperReply, PlatformError> {
        self.call("health", Map::new())
    }
    pub fn reset(&mut self, app: Option<&str>) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        if let Some(app) = app {
            args.insert("app".into(), Value::String(app.into()));
        }
        self.call("reset", args)
    }
    pub fn ax(&mut self, app: &str) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.into()));
        self.call("ax", args)
    }
    pub fn ax_directory(&mut self, app: &str) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.into()));
        self.call("ax.directory", args)
    }
    pub fn ax_directory_local(&mut self, app: &str) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.into()));
        self.call("ax.directory.local", args)
    }
    pub fn ax_directory_window(
        &mut self,
        app: &str,
        window_id: Option<u32>,
        direction: Option<&str>,
    ) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.into()));
        if let Some(window_id) = window_id {
            args.insert("window_id".into(), Value::from(window_id));
        }
        if let Some(direction) = direction {
            args.insert("direction".into(), Value::String(direction.into()));
        }
        self.call("ax.directory.window", args)
    }
    pub fn ax_query(&mut self, app: &str) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.into()));
        self.call("ax.query", args)
    }
    pub fn ax_controls(&mut self, app: &str) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.into()));
        self.call("ax.controls", args)
    }
    pub fn ax_controls_table(&mut self, app: &str) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.into()));
        self.call("ax.controls.table", args)
    }
    pub fn open_folder(
        &mut self,
        token: &str,
        gesture: Option<&str>,
    ) -> Result<HelperReply, PlatformError> {
        let mut args = Map::new();
        args.insert("token".into(), Value::String(token.into()));
        if let Some(gesture) = gesture {
            args.insert("gesture".into(), Value::String(gesture.into()));
        }
        self.call("open_folder", args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// Fake transport that records sent lines and returns scripted incoming lines.
    struct FakeTransport {
        sent: Arc<Mutex<Vec<String>>>,
        incoming: VecDeque<String>,
    }
    impl HelperTransport for FakeTransport {
        fn send_line(&mut self, line: &str) -> Result<(), PlatformError> {
            self.sent.lock().expect("lock").push(line.to_string());
            Ok(())
        }
        fn recv_line(&mut self) -> Result<String, PlatformError> {
            self.incoming
                .pop_front()
                .ok_or_else(|| PlatformError::Io("no scripted reply".into()))
        }
    }

    fn transport(lines: &[&str]) -> (FakeTransport, Arc<Mutex<Vec<String>>>) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let incoming = lines.iter().map(|s| s.to_string()).collect();
        (
            FakeTransport {
                sent: sent.clone(),
                incoming,
            },
            sent,
        )
    }

    #[test]
    fn sends_auth_token_and_matches_reply_id() {
        let (t, sent) = transport(&[
            r#"{"id":99,"ok":true,"text":"unrelated"}"#,
            r#"{"id":1,"ok":true,"pid":1234}"#,
        ]);
        let mut c = MacosHelperClient::new(t).with_auth("secret-token");
        let reply = c.health().unwrap();
        assert!(reply.ok);
        assert_eq!(reply.payload["pid"], 1234);
        let line = sent.lock().unwrap()[0].clone();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["op"], "health");
        assert_eq!(v["auth"], "secret-token");
        assert_eq!(v["id"], 1);
    }

    #[test]
    fn malformed_reply_is_protocol_error() {
        let (t, _) = transport(&["not json"]);
        let mut c = MacosHelperClient::new(t);
        let err = c.reset(None).unwrap_err();
        assert_eq!(err.code(), "protocol");
    }

    #[test]
    fn helper_error_reply_is_returned_to_caller() {
        let (t, _) =
            transport(&[r#"{"id":1,"ok":false,"code":"needs_focus","error":"needs-focus: x"}"#]);
        let mut c = MacosHelperClient::new(t);
        let reply = c.ax("Safari").unwrap();
        assert!(!reply.ok);
        assert_eq!(reply.code.as_deref(), Some("needs_focus"));
    }

    #[test]
    fn directory_controls_and_open_folder_ops_match_helper_contract() {
        let lines = [
            r#"{"id":1,"ok":true,"rows":[],"directory_token":"dir_a"}"#,
            r#"{"id":2,"ok":true,"rows":[],"directory_token":"dir_local-a"}"#,
            r#"{"id":3,"ok":true,"rows":[],"direction":"left"}"#,
            r#"{"id":4,"ok":true,"candidates":[]}"#,
            r#"{"id":5,"ok":true,"candidates":[]}"#,
            r#"{"id":6,"ok":true,"tables":[]}"#,
            r#"{"id":7,"ok":true,"opened":true,"effect":"unverifiable"}"#,
        ];
        let (t, sent) = transport(&lines);
        let mut c = MacosHelperClient::new(t);
        c.ax_directory("Finder").unwrap();
        c.ax_directory_local("Finder").unwrap();
        c.ax_directory_window("Finder", Some(7), Some("left"))
            .unwrap();
        c.ax_query("Finder").unwrap();
        c.ax_controls("Finder").unwrap();
        c.ax_controls_table("Finder").unwrap();
        c.open_folder("dir_a", Some("double")).unwrap();
        let sent = sent.lock().unwrap();
        let values: Vec<Value> = sent
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            values
                .iter()
                .map(|v| v["op"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec![
                "ax.directory",
                "ax.directory.local",
                "ax.directory.window",
                "ax.query",
                "ax.controls",
                "ax.controls.table",
                "open_folder"
            ]
        );
        assert_eq!(values[2]["window_id"], 7);
        assert_eq!(values[2]["direction"], "left");
        assert_eq!(values[6]["token"], "dir_a");
        assert_eq!(values[6]["gesture"], "double");
    }
}
