//! Update HTTP client with redirect whitelist, bounded reads and retry helpers.
#![forbid(unsafe_code)]

use std::time::Duration;

use crate::CliError;

use super::manifest::MAX_MANIFEST_BYTES;
use super::url_policy::{origin_from_str, same_origin, validate_update_url};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpOptions {
    pub timeout: Duration,
    pub connect_timeout: Duration,
    pub max_attempts: u32,
    pub retry_backoff: Duration,
}

impl Default for HttpOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(5),
            max_attempts: 3,
            retry_backoff: Duration::from_millis(100),
        }
    }
}

impl HttpOptions {
    pub fn bounded_attempts(&self) -> u32 {
        self.max_attempts.max(1)
    }
}

pub fn build_client(base_url: &str, options: &HttpOptions) -> Result<reqwest::Client, CliError> {
    let allowed = origin_from_str(base_url)
        .ok_or_else(|| CliError::InvalidArgs("update URL must be https or loopback http".into()))?;
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("too many update redirects");
        }
        if same_origin(&allowed, attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("update redirect target is not allowed")
        }
    });
    reqwest::Client::builder()
        .redirect(policy)
        .timeout(options.timeout)
        .connect_timeout(options.connect_timeout)
        .build()
        .map_err(|error| {
            CliError::Io(format!(
                "cannot build update HTTP client: {}",
                error.without_url()
            ))
        })
}

pub fn map_reqwest_error(error: reqwest::Error, what: &str) -> CliError {
    if error.is_redirect() {
        CliError::Unavailable(format!("{what} redirect was rejected"))
    } else if error.is_timeout() {
        CliError::Unavailable(format!("{what} timed out"))
    } else if error.is_connect() {
        CliError::Unavailable(format!("{what} host is not reachable"))
    } else {
        CliError::Io(format!("{what} request failed: {}", error.without_url()))
    }
}

pub fn retryable_error(error: &reqwest::Error) -> bool {
    !error.is_redirect() && (error.is_timeout() || error.is_connect() || error.is_request())
}

pub fn retryable_status(status: u16) -> bool {
    status == 408 || status == 429 || (500..600).contains(&status)
}

pub fn status_error(status: u16, what: &str) -> CliError {
    let message = format!("{what} returned HTTP {status}");
    match status {
        400 | 422 => CliError::InvalidArgs(message),
        401 | 403 => CliError::Unauthorized(message),
        409 => CliError::Conflict(message),
        _ => CliError::Unavailable(message),
    }
}

pub async fn read_bounded(
    response: reqwest::Response,
    limit: usize,
    too_large: &str,
) -> Result<Vec<u8>, CliError> {
    let mut response = response;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        CliError::Io(format!(
            "failed to read update response: {}",
            error.without_url()
        ))
    })? {
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(CliError::Io(too_large.to_string()));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Fetch and bound-check a manifest over HTTP(S) with the redirect whitelist.
pub fn fetch_manifest(url: &str, options: &HttpOptions) -> Result<Vec<u8>, CliError> {
    validate_update_url(url)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| CliError::Io(format!("cannot build update HTTP runtime: {error}")))?;
    runtime.block_on(fetch_manifest_async(url, options))
}

async fn fetch_manifest_async(url: &str, options: &HttpOptions) -> Result<Vec<u8>, CliError> {
    let client = build_client(url, options)?;
    let attempts = options.bounded_attempts();
    for attempt in 0..attempts {
        let result = client
            .get(url)
            .header("Accept", "application/json")
            .send()
            .await;
        match result {
            Ok(response) => {
                let status = response.status().as_u16();
                if (200..300).contains(&status) {
                    return read_bounded(
                        response,
                        MAX_MANIFEST_BYTES,
                        "update manifest is too large",
                    )
                    .await;
                }
                if retryable_status(status) && attempt + 1 < attempts {
                    sleep_backoff(options, attempt).await;
                    continue;
                }
                return Err(status_error(status, "update manifest"));
            }
            Err(error) => {
                if retryable_error(&error) && attempt + 1 < attempts {
                    sleep_backoff(options, attempt).await;
                    continue;
                }
                return Err(map_reqwest_error(error, "update manifest"));
            }
        }
    }
    Err(CliError::Unavailable(
        "update manifest request failed after retries".into(),
    ))
}

pub async fn sleep_backoff(options: &HttpOptions, attempt: u32) {
    let factor = 1u32.checked_shl(attempt.min(5)).unwrap_or(32);
    let delay = options.retry_backoff.saturating_mul(factor.max(1));
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }
}
