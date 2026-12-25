use std::time::Instant;

use futures_util::StreamExt;
use serde_json::Value;

use crate::cancel::CancelToken;
use crate::sse::{SseEvent, SseParser};
use crate::transport::{HttpProviderClient, StreamControl, TransportError};
use crate::transport_error::map_reqwest;

pub(crate) async fn post_json(
    client: &HttpProviderClient,
    url: &str,
    headers: &[(&str, &str)],
    body: &Value,
    cancel: &CancelToken,
) -> Result<Value, TransportError> {
    let parsed = client.authorize_http_url(url)?;
    let start = Instant::now();
    let mut attempt = 0u32;
    loop {
        attempt += 1;
        match post_json_once(client, &parsed, headers, body, cancel).await {
            Ok(value) => return Ok(value),
            Err(err) => {
                if !err.retryable() || attempt >= client.cfg.retry.max_attempts {
                    return Err(err);
                }
                if !wait_backoff(client, attempt, start, cancel).await? {
                    return Err(err);
                }
            }
        }
    }
}

async fn post_json_once(
    client: &HttpProviderClient,
    url: &reqwest::Url,
    headers: &[(&str, &str)],
    body: &Value,
    cancel: &CancelToken,
) -> Result<Value, TransportError> {
    if cancel.is_cancelled() {
        return Err(TransportError::Cancelled);
    }
    let request = client.build_request(url, headers, body)?;
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(TransportError::Cancelled),
        result = tokio::time::timeout(client.cfg.request_timeout, request.send()) => match result {
            Err(_) => return Err(TransportError::Timeout),
            Ok(Ok(resp)) => resp,
            Ok(Err(err)) => return Err(map_reqwest(err)),
        },
    };
    let status = response.status();
    if !status.is_success() {
        return Err(TransportError::HttpStatus {
            status: status.as_u16(),
        });
    }
    let bytes = tokio::time::timeout(
        client.cfg.request_timeout,
        read_body_limited(client, response, cancel),
    )
    .await
    .map_err(|_| TransportError::Timeout)??;
    serde_json::from_slice(&bytes).map_err(|e| TransportError::InvalidResponse(e.to_string()))
}

async fn read_body_limited(
    client: &HttpProviderClient,
    response: reqwest::Response,
    cancel: &CancelToken,
) -> Result<Vec<u8>, TransportError> {
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(TransportError::Cancelled),
            result = tokio::time::timeout(client.cfg.read_timeout, stream.next()) => match result {
                Err(_) => return Err(TransportError::Timeout),
                Ok(next) => next,
            },
        };
        match next {
            None => break,
            Some(Err(err)) => return Err(map_reqwest(err)),
            Some(Ok(bytes)) => {
                if body.len().saturating_add(bytes.len()) > client.cfg.max_response_bytes {
                    return Err(TransportError::TooLarge);
                }
                body.extend_from_slice(&bytes);
            }
        }
    }
    Ok(body)
}

pub(crate) async fn stream_sse<F>(
    client: &HttpProviderClient,
    url: &str,
    headers: &[(&str, &str)],
    body: &Value,
    cancel: &CancelToken,
    mut on_event: F,
) -> Result<(), TransportError>
where
    F: FnMut(SseEvent) -> Result<StreamControl, TransportError>,
{
    let parsed = client.authorize_http_url(url)?;
    let response = send_with_retry(client, &parsed, headers, body, cancel).await?;
    let mut stream = response.bytes_stream();
    let mut parser = SseParser::new(client.cfg.sse_limits);
    let mut total = 0usize;
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(TransportError::Cancelled),
            result = tokio::time::timeout(client.cfg.read_timeout, stream.next()) => match result {
                Err(_) => return Err(TransportError::Timeout),
                Ok(next) => next,
            },
        };
        match next {
            None => break,
            Some(Err(err)) => return Err(map_reqwest(err)),
            Some(Ok(bytes)) => {
                total = total.saturating_add(bytes.len());
                if total > client.cfg.max_response_bytes {
                    return Err(TransportError::TooLarge);
                }
                for event in parser.feed(&bytes)? {
                    if on_event(event)? == StreamControl::Stop {
                        return Ok(());
                    }
                }
            }
        }
    }
    for event in parser.flush()? {
        let _ = on_event(event)?;
    }
    Ok(())
}

async fn send_with_retry(
    client: &HttpProviderClient,
    url: &reqwest::Url,
    headers: &[(&str, &str)],
    body: &Value,
    cancel: &CancelToken,
) -> Result<reqwest::Response, TransportError> {
    let start = Instant::now();
    let mut attempt = 0u32;
    loop {
        attempt += 1;
        if cancel.is_cancelled() {
            return Err(TransportError::Cancelled);
        }
        let request = client.build_request(url, headers, body)?;
        let result = tokio::select! {
            _ = cancel.cancelled() => return Err(TransportError::Cancelled),
            result = tokio::time::timeout(client.cfg.request_timeout, request.send()) => match result {
                Err(_) => Err(TransportError::Timeout),
                Ok(Ok(resp)) if resp.status().is_success() => Ok(resp),
                Ok(Ok(resp)) => Err(TransportError::HttpStatus {
                    status: resp.status().as_u16(),
                }),
                Ok(Err(err)) => Err(map_reqwest(err)),
            },
        };
        match result {
            Ok(resp) => return Ok(resp),
            Err(err) => {
                if !err.retryable() || attempt >= client.cfg.retry.max_attempts {
                    return Err(err);
                }
                if !wait_backoff(client, attempt, start, cancel).await? {
                    return Err(err);
                }
            }
        }
    }
}

async fn wait_backoff(
    client: &HttpProviderClient,
    failed_attempt: u32,
    start: Instant,
    cancel: &CancelToken,
) -> Result<bool, TransportError> {
    let Some(delay) = client.cfg.retry.delay_for(failed_attempt, start.elapsed()) else {
        return Ok(false);
    };
    if delay.is_zero() {
        return if cancel.is_cancelled() {
            Err(TransportError::Cancelled)
        } else {
            Ok(true)
        };
    }
    tokio::select! {
        _ = cancel.cancelled() => Err(TransportError::Cancelled),
        _ = tokio::time::sleep(delay) => Ok(true),
    }
}
