//! Auth/health helpers for the stateful HTTP endpoint.
use std::time::Duration;

use crate::client_tokens::{
    authenticate_request, http_error_json, AuthDecision, AuthFailure, TOKEN_SCOPE_DENIED,
};
use crate::endpoint::{method_not_allowed, HttpState, STATUS_PATH};
use crate::http::{empty, header_value, json_response, HttpResponse};
use crate::policy::SessionPolicy;

pub(crate) fn handle_health(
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

pub(crate) fn auth_failure_response(state: &HttpState, failure: &AuthFailure) -> HttpResponse {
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

pub(crate) fn scope_denied_response() -> HttpResponse {
    json_response(
        403,
        http_error_json(
            TOKEN_SCOPE_DENIED,
            "Per-client token is not allowed on this route",
        )
        .into_bytes(),
    )
}

pub(crate) fn allow_methods(policy: SessionPolicy) -> &'static str {
    match policy {
        SessionPolicy::Stateless => "POST",
        SessionPolicy::Optional | SessionPolicy::Required => "GET, POST, DELETE",
    }
}

pub(crate) fn retry_after(retry: Duration) -> String {
    (retry.as_secs_f64().ceil() as u64).max(1).to_string()
}
