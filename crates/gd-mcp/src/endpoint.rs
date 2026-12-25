//! Stateful MCP Streamable HTTP endpoint: sessions, SSE `GET`, `DELETE` and `/health`.
use std::time::{Duration, Instant};

use crate::client_tokens::{
    authenticate_request, client_identity, http_error_json, AuthDecision, AuthFailure,
    TOKEN_SCOPE_DENIED,
};
use crate::control_plane::{handle_control_request, is_control_path, ControlPlane};
use crate::endpoint_mcp::{handle_delete, handle_get, handle_post};
use crate::health::HealthInfo;
use crate::http::{empty, header_value, headers_bounded, json_response, HttpResponse, MCP_PATH};
use crate::policy::{HttpPolicy, SessionPolicy};
use crate::rate_limit::RateLimiter;
use crate::registry::CallIdentity;
use crate::server::McpServer;
use crate::session::McpSessionStore;
use crate::session_stream::SseSubscription;

pub const HEALTH_PATH: &str = "/health";
pub const STATUS_PATH: &str = "/status";

/// Shared, cheaply cloneable state behind the loopback HTTP server.
#[derive(Clone)]
pub struct HttpState {
    pub sessions: McpSessionStore,
    pub policy: HttpPolicy,
    pub health: HealthInfo,
    control: ControlPlane,
    rate_limiter: RateLimiter,
    started_at: Instant,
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

/// Outcome of mapping one HTTP request: a complete response or an SSE stream.
pub enum HttpAction {
    Response(HttpResponse),
    Stream(HttpStream),
}

pub struct HttpStream {
    pub headers: Vec<(String, String)>,
    pub subscription: SseSubscription,
    pub keep_alive: Duration,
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
            "POST" => HttpAction::Response(handle_post(server, state, headers, body, &identity)),
            "GET" => handle_get(state, headers),
            "DELETE" => HttpAction::Response(handle_delete(state, headers)),
            _ => HttpAction::Response(method_not_allowed(allow_methods(
                state.policy.session_policy,
            ))),
        };
    }
    if is_control_path(route) {
        return HttpAction::Response(handle_control(state, method, route, headers, body));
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

fn handle_health(
    state: &HttpState,
    method: &str,
    route: &str,
    headers: &[(String, String)],
) -> HttpResponse {
    if !state.policy.origin.allows(header_value(headers, "origin")) {
        return empty(403);
    }
    if state.policy.protect_health {
        if let Err(failure) = authenticate_request(&state.policy, headers) {
            return auth_failure_response(state, &failure);
        }
    }
    // `/health` stays public; `/status` rejects per-client tokens when presented
    // (owner/master tokens and unauthenticated local probes still work).
    if route == STATUS_PATH && header_value(headers, "authorization").is_some() {
        match authenticate_request(&state.policy, headers) {
            Err(failure) => return auth_failure_response(state, &failure),
            Ok(AuthDecision::Client(_)) => return scope_denied_response(),
            Ok(_) => {}
        }
    }
    if method != "GET" {
        return method_not_allowed("GET");
    }
    if let Err(retry) = state.rate_limiter.try_acquire() {
        let mut response = empty(429);
        response
            .headers
            .push(("Retry-After".into(), retry_after(retry)));
        return response;
    }
    let json = state.health.to_json(
        state.sessions.session_count(),
        state.started_at.elapsed().as_millis(),
    );
    json_response(200, json.to_string().into_bytes())
}

fn handle_control(
    state: &HttpState,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> HttpResponse {
    if !state.policy.origin.allows(header_value(headers, "origin")) {
        return empty(403);
    }
    let decision = match authenticate_request(&state.policy, headers) {
        Ok(decision) => decision,
        Err(failure) => return auth_failure_response(state, &failure),
    };
    if matches!(decision, AuthDecision::Client(_)) {
        return scope_denied_response();
    }
    if let Err(retry) = state.rate_limiter.try_acquire() {
        let mut response = empty(429);
        response
            .headers
            .push(("Retry-After".into(), retry_after(retry)));
        return response;
    }
    handle_control_request(&state.control, method, path, headers, body)
}

fn auth_failure_response(state: &HttpState, failure: &AuthFailure) -> HttpResponse {
    if state.policy.client_tokens.is_some() {
        let mut response = json_response(
            failure.status,
            http_error_json(failure.code, failure.message).into_bytes(),
        );
        if failure.status == 401 {
            response
                .headers
                .push(("WWW-Authenticate".into(), "Bearer".into()));
        }
        response
    } else {
        let mut response = empty(failure.status);
        if failure.status == 401 {
            response
                .headers
                .push(("WWW-Authenticate".into(), "Bearer".into()));
        }
        response
    }
}

fn scope_denied_response() -> HttpResponse {
    json_response(
        403,
        http_error_json(
            TOKEN_SCOPE_DENIED,
            "Per-client token is not allowed on this route",
        )
        .into_bytes(),
    )
}

fn allow_methods(policy: SessionPolicy) -> &'static str {
    match policy {
        SessionPolicy::Stateless => "POST",
        SessionPolicy::Optional | SessionPolicy::Required => "GET, POST, DELETE",
    }
}

fn retry_after(retry: Duration) -> String {
    (retry.as_secs_f64().ceil() as u64).max(1).to_string()
}

pub(crate) fn method_not_allowed(allow: &str) -> HttpResponse {
    let mut response = empty(405);
    response.headers.push(("Allow".into(), allow.into()));
    response
}
