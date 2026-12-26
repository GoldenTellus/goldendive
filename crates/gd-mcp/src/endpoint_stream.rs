//! HTTP action/stream types shared by the stateful endpoint and channel SSE.
use std::time::Duration;

use crate::agent_events::AgentEventSubscription;
use crate::channel::subscriptions::ChannelSubscription;
use crate::http::HttpResponse;
use crate::session_stream::{SseSubscription, StreamRecv};

/// Outcome of mapping one HTTP request: a complete response or an SSE stream.
pub enum HttpAction {
    Response(HttpResponse),
    Stream(Box<HttpStream>),
}

/// SSE stream source: MCP session events or channel events.
pub enum StreamSource {
    Session(SseSubscription),
    Channel(ChannelSubscription),
    AgentEvents(AgentEventSubscription),
}

pub struct HttpStream {
    pub headers: Vec<(String, String)>,
    pub source: StreamSource,
    pub keep_alive: Duration,
}

impl StreamSource {
    pub(crate) fn recv_timeout(&self, timeout: Duration) -> StreamRecv {
        match self {
            Self::Session(subscription) => subscription.recv_timeout(timeout),
            Self::Channel(subscription) => subscription.recv_timeout(timeout),
            Self::AgentEvents(subscription) => subscription.recv_timeout(timeout),
        }
    }

    pub(crate) fn session_id(&self) -> Option<&str> {
        match self {
            Self::Session(subscription) => Some(subscription.session_id()),
            Self::Channel(_) | Self::AgentEvents(_) => None,
        }
    }

    pub(crate) fn is_alive(&self) -> bool {
        match self {
            Self::Session(_) | Self::AgentEvents(_) => true,
            Self::Channel(subscription) => subscription.is_alive(),
        }
    }
}
