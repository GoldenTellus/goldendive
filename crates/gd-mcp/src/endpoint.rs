//! Stateful MCP Streamable HTTP endpoint: sessions, SSE `GET`, `DELETE` and `/health`.
use std::sync::Arc;
use std::time::Instant;

use crate::client_tokens::{authenticate_request, client_identity, client_label, AuthDecision};
use crate::client_usage::{operation_from_body, ClientUsageLog};
use crate::control_plane::{handle_control_request, is_control_path, ControlPlane};
use crate::endpoint_auth::{
    allow_methods, auth_failure_response, handle_health, retry_after, scope_denied_response,
};
use crate::endpoint_mcp::{handle_delete, handle_get, handle_post};
pub use crate::endpoint_stream::{HttpAction, HttpStream};
use crate::health::HealthInfo;
use crate::http::{empty, header_value, headers_bounded, json_response, HttpResponse, MCP_PATH};
use crate::policy::HttpPolicy;
use crate::rate_limit::RateLimiter;
use crate::registry::CallIdentity;
use crate::server::McpServer;
use crate::session::McpSessionStore;

pub const HEALTH_PATH: &str = "/health";
pub const STATUS_PATH: &str = "/status";

/// Shared, cheaply cloneable state behind the loopback HTTP server.
#[derive(Clone)]
pub struct HttpState {
    pub sessions: McpSessionStore,
    pub policy: HttpPolicy,
    pub health: HealthInfo,
    control: ControlPlane,
    client_usage: Option<Arc<ClientUsageLog>>,
    pub(crate) rate_limiter: RateLimiter,
    pub(crate) started_at: Instant,
}

impl Default for HttpState {
    fn default() -> Self {
        Self::new(
            HttpPolicy::default(),
            McpSessionStore::new(Default::default()),
            HealthInfo::default(),
        )
    }
}

impl HttpState {
    pub fn new(policy: HttpPolicy, sessions: McpSessionStore, health: HealthInfo) -> Self {
        let rate_limiter = RateLimiter::new(policy.rate_limit);
        Self {
            sessions,
            policy,
            health,
            control: ControlPlane::default(),
            client_usage: None,
            rate_limiter,
            started_at: Instant::now(),
        }
    }

    pub fn with_policy(mut self, policy: HttpPolicy) -> Self {
        self.rate_limiter = RateLimiter::new(policy.rate_limit);
        self.policy = policy;
        self
    }

    pub fn with_sessions(mut self, sessions: McpSessionStore) -> Self {
        self.sessions = sessions;
        self
    }

    pub fn with_health(mut self, health: HealthInfo) -> Self {
        self.health = health;
        self
    }

    pub fn with_control_plane(mut self, control: ControlPlane) -> Self {
        self.control = control;
        self
    }

    /// Record bounded client usage (`{ts,client,op,ok}`) for POST `/mcp`.
    pub fn with_client_usage(mut self, usage: Arc<ClientUsageLog>) -> Self {
        self.client_usage = Some(usage);
        self
    }

    pub fn control_plane(&self) -> &ControlPlane {
        &self.control
    }

    pub fn sessions(&self) -> &McpSessionStore {
        &self.sessions
    }

    pub fn policy(&self) -> &HttpPolicy {
        &self.policy
    }
}

/// Map one request to a response or SSE stream using shared session/policy state.
pub fn handle_http_action(
    server: &McpServer<'_>,
    state: &HttpState,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpAction {
    if !headers_bounded(headers) {
        return HttpAction::Response(empty(431));
    }
    let (route, query) = match path.split_once('?') {
        Some((route, query)) => (route, Some(query)),
        None => (path, None),
    };
    if route == HEALTH_PATH || route == STATUS_PATH {
        return HttpAction::Response(handle_health(state, method, route, headers));
    }
    if route == MCP_PATH {
        if !state.policy.origin.allows(header_value(headers, "origin")) {
            return HttpAction::Response(empty(403));
        }
        let decision = match authenticate_request(&state.policy, headers) {
            Ok(decision) => decision,
            Err(failure) => {
                return HttpAction::Response(auth_failure_response(state, &failure));
            }
        };
        let identity = match &decision {
            AuthDecision::Client(grant) => client_identity(grant, headers, query),
            AuthDecision::Open | AuthDecision::Master => CallIdentity::default(),
        };
        if let Err(retry) = state.rate_limiter.try_acquire() {
            let mut response = empty(429);
            response
                .headers
                .push(("Retry-After".into(), retry_after(retry)));
            return HttpAction::Response(response);
        }
        return match method {
            "POST" => {
                let response = handle_post(server, state, headers, body, &identity);
                if let Some(usage) = &state.client_usage {
                    let client = client_label(headers, query);
                    if let Some(op) = operation_from_body(body) {
                        usage.record(&client, &op, response.status < 400);
                    }
                }
                HttpAction::Response(response)
            }
            "GET" => handle_get(state, headers),
            "DELETE" => HttpAction::Response(handle_delete(state, headers)),
            _ => HttpAction::Response(method_not_allowed(allow_methods(
                state.policy.session_policy,
            ))),
        };
    }
    if is_control_path(route) {
        return handle_control(state, method, route, query, headers, body);
    }
    match authenticate_request(&state.policy, headers) {
        Err(failure) => HttpAction::Response(auth_failure_response(state, &failure)),
        Ok(AuthDecision::Client(_)) => HttpAction::Response(scope_denied_response()),
        Ok(_) => HttpAction::Response(empty(404)),
    }
}

/// Convenience wrapper for non-streaming tests/callers; an SSE action becomes
/// a `200` response with SSE headers and an empty body.
pub fn handle_http_request_with(
    server: &McpServer<'_>,
    state: &HttpState,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    match handle_http_action(server, state, method, path, headers, body) {
        HttpAction::Response(response) => response,
        HttpAction::Stream(stream) => HttpResponse {
            status: 200,
            headers: stream.headers,
            body: Vec::new(),
        },
    }
}

fn handle_control(
    state: &HttpState,
    method: &str,
    path: &str,
    query: Option<&str>,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpAction {
    let channel_route = crate::channel::is_channel_path(path);
    if channel_route && header_value(headers, "origin").is_some() {
        return HttpAction::Response(json_response(
            403,
            b"{\"error\":{\"code\":\"origin_not_allowed\",\"message\":\"channel requests with an Origin header are rejected\"}}"
                .to_vec(),
        ));
    }
    if !state.policy.origin.allows(header_value(headers, "origin")) {
        return HttpAction::Response(empty(403));
    }
    let decision = match authenticate_request(&state.policy, headers) {
        Ok(decision) => decision,
        Err(failure) => return HttpAction::Response(auth_failure_response(state, &failure)),
    };
    if matches!(decision, AuthDecision::Client(_)) {
        return HttpAction::Response(scope_denied_response());
    }
    if let Err(retry) = state.rate_limiter.try_acquire() {
        let mut response = empty(429);
        response
            .headers
            .push(("Retry-After".into(), retry_after(retry)));
        return HttpAction::Response(response);
    }
    if path == crate::agent_events::AGENT_EVENTS_PATH {
        if header_value(headers, "origin").is_some() {
            return HttpAction::Response(json_response(
                403,
                b"{\"error\":{\"code\":\"origin_not_allowed\",\"message\":\"agent requests with an Origin header are rejected\"}}"
                    .to_vec(),
            ));
        }
        if method != "GET" {
            return HttpAction::Response(method_not_allowed("GET"));
        }
        return match state.control.agent_events().handle_sse(
            headers,
            query,
            state.policy.sse_keep_alive,
        ) {
            Ok(stream) => HttpAction::Stream(Box::new(stream)),
            Err(error) => HttpAction::Response(error.to_response()),
        };
    }
    if channel_route && path == crate::channel::CHANNEL_ATTACH_PATH && method == "GET" {
        return match crate::channel::handle_channel_attach_sse(
            state.control.channel_hub(),
            headers,
            query,
            state.policy.sse_keep_alive,
        ) {
            Ok(stream) => HttpAction::Stream(Box::new(stream)),
            Err(error) => HttpAction::Response(error.to_response()),
        };
    }
    let target = match query {
        Some(query) => format!("{path}?{query}"),
        None => path.to_string(),
    };
    HttpAction::Response(handle_control_request(
        &state.control,
        method,
        &target,
        headers,
        body,
    ))
}

pub(crate) fn method_not_allowed(allow: &str) -> HttpResponse {
    let mut response = empty(405);
    response.headers.push(("Allow".into(), allow.into()));
    response
}
