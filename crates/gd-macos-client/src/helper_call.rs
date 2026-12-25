//! Injected JSONL helper call abstraction for voice/audio adapters.
//!
//! `gd-stt` and `gd-live` talk to the native helper through [`HelperJsonlCall`]
//! rather than a concrete socket. The real [`MacosHelperClient`] implements the
//! trait (id matching, auth token injection and the 1 MiB line cap come from
//! the client/transport), while tests provide a scripted fake implementing the
//! same request/reply boundary. [`SharedHelperJsonl`] lets capture, playback and
//! TTS adapters share one blocking helper connection behind a mutex.

use std::sync::{Arc, Mutex};

use gd_platform::{HelperReply, PlatformError};
use serde_json::{Map, Value};

use crate::client::MacosHelperClient;
use crate::transport::HelperTransport;

/// Environment variable carrying the helper auth token (same as the native helper).
pub const HELPER_TOKEN_ENV: &str = "GOLDENDIVE_HELPER_TOKEN";

/// One logical JSONL request/reply boundary with the native helper.
///
/// Implementations must preserve request/reply matching and must not log request
/// arguments (which can contain PCM audio, spoken text or the auth token).
pub trait HelperJsonlCall: Send {
    fn call_helper(
        &mut self,
        op: &str,
        args: Map<String, Value>,
    ) -> Result<HelperReply, PlatformError>;
}

impl<T: HelperTransport + Send> HelperJsonlCall for MacosHelperClient<T> {
    fn call_helper(
        &mut self,
        op: &str,
        args: Map<String, Value>,
    ) -> Result<HelperReply, PlatformError> {
        self.call(op, args)
    }
}

impl<C: HelperJsonlCall + ?Sized> HelperJsonlCall for Box<C> {
    fn call_helper(
        &mut self,
        op: &str,
        args: Map<String, Value>,
    ) -> Result<HelperReply, PlatformError> {
        (**self).call_helper(op, args)
    }
}

/// Cloneable handle over one helper JSONL call endpoint.
///
/// Calls are serialized through the mutex; the token (owned by the client) is
/// never cloned or formatted here.
pub struct SharedHelperJsonl<C> {
    inner: Arc<Mutex<C>>,
}

impl<C> Clone for SharedHelperJsonl<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<C> SharedHelperJsonl<C> {
    pub fn new(call: C) -> Self {
        Self {
            inner: Arc::new(Mutex::new(call)),
        }
    }

    pub fn from_arc(inner: Arc<Mutex<C>>) -> Self {
        Self { inner }
    }

    pub fn inner(&self) -> &Arc<Mutex<C>> {
        &self.inner
    }
}

impl<C: HelperJsonlCall> HelperJsonlCall for SharedHelperJsonl<C> {
    fn call_helper(
        &mut self,
        op: &str,
        args: Map<String, Value>,
    ) -> Result<HelperReply, PlatformError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| PlatformError::Io("helper call lock poisoned".into()))?;
        guard.call_helper(op, args)
    }
}

/// Read `GOLDENDIVE_HELPER_TOKEN`; empty values are treated as absent (development mode).
pub fn helper_auth_token_from_env() -> Option<String> {
    std::env::var(HELPER_TOKEN_ENV)
        .ok()
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HelperTransport;
    use std::collections::VecDeque;

    struct FakeTransport {
        sent: Arc<Mutex<Vec<String>>>,
        incoming: VecDeque<String>,
    }

    impl HelperTransport for FakeTransport {
        fn send_line(&mut self, line: &str) -> Result<(), PlatformError> {
            self.sent.lock().unwrap().push(line.to_string());
            Ok(())
        }

        fn recv_line(&mut self) -> Result<String, PlatformError> {
            self.incoming
                .pop_front()
                .ok_or_else(|| PlatformError::Io("no scripted reply".into()))
        }
    }

    #[test]
    fn client_implements_helper_jsonl_call_with_auth_and_id_matching() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let transport = FakeTransport {
            sent: sent.clone(),
            incoming: VecDeque::from([
                r#"{"id":7,"ok":true,"ignored":1}"#.to_string(),
                r#"{"id":1,"ok":true,"pid":42}"#.to_string(),
            ]),
        };
        let client = MacosHelperClient::new(transport).with_auth("secret");
        let shared = SharedHelperJsonl::new(client);
        let mut first = shared.clone();
        let reply = first
            .call_helper("health", Map::new())
            .expect("health reply");
        assert_eq!(reply.id, 1);
        assert_eq!(reply.payload["pid"], 42);
        let lines = sent.lock().unwrap();
        let request: Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(request["id"], 1);
        assert_eq!(request["op"], "health");
        assert_eq!(request["auth"], "secret");
    }
}
