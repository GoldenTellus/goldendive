use std::sync::Mutex;

use serde_json::json;

use crate::helper::{HelperReply, HelperRequest};

/// Scriptable in-memory fake for helper JSONL requests.
#[derive(Debug)]
pub struct FakeHelper {
    requests: Mutex<Vec<HelperRequest>>,
    fail_next: Mutex<Option<&'static str>>,
}

impl Default for FakeHelper {
    fn default() -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            fail_next: Mutex::new(None),
        }
    }
}

impl FakeHelper {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn requests(&self) -> Vec<HelperRequest> {
        self.requests.lock().expect("lock").clone()
    }
    pub fn fail_next(&self, code: &'static str) {
        *self.fail_next.lock().expect("lock") = Some(code);
    }
    /// Handle one request, returning a HelperReply shaped like the JSONL helper protocol.
    pub fn reply(&self, req: HelperRequest) -> HelperReply {
        self.requests.lock().expect("lock").push(req.clone());
        if let Some(code) = self.fail_next.lock().expect("lock").take() {
            return HelperReply {
                id: req.id,
                ok: false,
                code: Some(code.into()),
                error: Some(format!("{code}: fake failure")),
                payload: Default::default(),
            };
        }
        let payload = match req.op.as_str() {
            "ping" | "health" => {
                json!({"pid": 1234, "accessibility": true, "screenRecording": true})
            }
            "ax" => json!({"text": "0 window Test", "capture_id": "c1"}),
            "frame" => json!({"width": 1280, "height": 800, "seq": 1}),
            other => {
                return HelperReply {
                    id: req.id,
                    ok: false,
                    code: Some("unsupported".into()),
                    error: Some(format!("unsupported fake op: {other}")),
                    payload: Default::default(),
                };
            }
        };
        HelperReply {
            id: req.id,
            ok: true,
            code: None,
            error: None,
            payload: payload.as_object().cloned().unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fake_helper_handles_known_ops_and_tracks_requests() {
        let fake = FakeHelper::new();
        let r = fake.reply(HelperRequest::new(1, "health"));
        assert!(r.ok);
        assert_eq!(r.payload["pid"], 1234);
        let r = fake.reply(HelperRequest::new(2, "ax"));
        assert_eq!(r.payload["capture_id"], "c1");
        assert_eq!(fake.requests().len(), 2);
        let r = fake.reply(HelperRequest::new(3, "unknown"));
        assert!(!r.ok);
        assert_eq!(r.code.as_deref(), Some("unsupported"));
        fake.fail_next("permission");
        let r = fake.reply(HelperRequest::new(4, "ax"));
        assert_eq!(r.code.as_deref(), Some("permission"));
    }
}
