//! Artifact downloader: optional 6-way Range requests with single-stream
//! fallback, bounded retries/backoff, size limits and SHA-256 verification.
#![forbid(unsafe_code)]

use std::path::Path;

use tokio::task::JoinSet;

use crate::CliError;

use super::hash::{constant_time_eq, sha256_hex};
use super::http::{
    build_client, map_reqwest_error, read_bounded, retryable_error, retryable_status,
    sleep_backoff, status_error, HttpOptions,
};
use super::manifest::MAX_ARTIFACT_BYTES;
use super::staging::create_private_file_new;
use super::url_policy::validate_update_url;

pub const RANGE_THREADS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadReport {
    pub method: &'static str,
    pub requests: u32,
    pub sha256: String,
}

enum ChunkOutcome {
    Data(Vec<u8>),
    Fallback,
}

/// Download an artifact to `dest` (private 0600 file), verifying size and SHA-256.
pub fn download_artifact(
    url: &str,
    expected_size: u64,
    expected_sha256: &str,
    dest: &Path,
    options: &HttpOptions,
) -> Result<DownloadReport, CliError> {
    validate_update_url(url)?;
    if expected_size == 0 || expected_size > MAX_ARTIFACT_BYTES {
        return Err(CliError::InvalidArgs(
            "update artifact size is out of bounds".into(),
        ));
    }
    let expected_sha256 = expected_sha256.to_ascii_lowercase();
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CliError::InvalidArgs("update sha256 is invalid".into()));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| CliError::Io(format!("cannot build update HTTP runtime: {error}")))?;
    let (bytes, method, requests) = runtime.block_on(async {
        let client = build_client(url, options)?;
        if expected_size >= RANGE_THREADS as u64 {
            let (ranged, range_requests) =
                range_download(&client, url, expected_size, options).await?;
            if let Some(bytes) = ranged {
                return Ok::<_, CliError>((bytes, "range", range_requests));
            }
            let (bytes, single_requests) =
                single_download(&client, url, expected_size, options).await?;
            Ok((bytes, "single", range_requests + single_requests))
        } else {
            let (bytes, single_requests) =
                single_download(&client, url, expected_size, options).await?;
            Ok((bytes, "single", single_requests))
        }
    })?;
    if bytes.len() as u64 != expected_size {
        return Err(CliError::Io(
            "update artifact size does not match manifest".into(),
        ));
    }
    if !constant_time_eq(&sha256_hex(&bytes), &expected_sha256) {
        return Err(CliError::Io("update artifact SHA-256 mismatch".into()));
    }
    create_private_file_new(dest, &bytes)?;
    Ok(DownloadReport {
        method,
        requests,
        sha256: expected_sha256,
    })
}

async fn range_download(
    client: &reqwest::Client,
    url: &str,
    expected_size: u64,
    options: &HttpOptions,
) -> Result<(Option<Vec<u8>>, u32), CliError> {
    let chunk_size = expected_size.div_ceil(RANGE_THREADS as u64);
    let mut ranges = Vec::new();
    let mut start = 0u64;
    while start < expected_size {
        let end = (start + chunk_size - 1).min(expected_size - 1);
        ranges.push((start, end));
        start = end + 1;
    }
    let mut set = JoinSet::new();
    for (index, (start, end)) in ranges.iter().copied().enumerate() {
        let client = client.clone();
        let url = url.to_string();
        let options = options.clone();
        set.spawn(async move {
            let result = fetch_range(&client, &url, start, end, &options).await;
            (index, result)
        });
    }
    let mut parts: Vec<Option<Vec<u8>>> = vec![None; ranges.len()];
    let mut requests = 0u32;
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((index, Ok((ChunkOutcome::Data(data), used)))) => {
                requests += used;
                parts[index] = Some(data);
            }
            Ok((_, Ok((ChunkOutcome::Fallback, used)))) => {
                requests += used;
                set.abort_all();
                return Ok((None, requests));
            }
            Ok((_, Err(error))) => {
                set.abort_all();
                return Err(error);
            }
            Err(_) => {
                set.abort_all();
                return Err(CliError::Io("update range download task failed".into()));
            }
        }
    }
    let mut bytes = Vec::with_capacity(expected_size as usize);
    for part in parts {
        let part = part.ok_or_else(|| CliError::Io("update range download incomplete".into()))?;
        bytes.extend_from_slice(&part);
    }
    Ok((Some(bytes), requests))
}

async fn fetch_range(
    client: &reqwest::Client,
    url: &str,
    start: u64,
    end: u64,
    options: &HttpOptions,
) -> Result<(ChunkOutcome, u32), CliError> {
    let expected_len = (end - start + 1) as usize;
    let content_range_prefix = format!("bytes {start}-{end}/");
    let attempts = options.bounded_attempts();
    let mut used = 0u32;
    for attempt in 0..attempts {
        used += 1;
        let response = client
            .get(url)
            .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
            .send()
            .await;
        match response {
            Ok(response) => {
                let status = response.status().as_u16();
                if status == 206 {
                    let header_ok = response
                        .headers()
                        .get(reqwest::header::CONTENT_RANGE)
                        .and_then(|value| value.to_str().ok())
                        .map(|value| {
                            value.len() >= content_range_prefix.len()
                                && value[..content_range_prefix.len()]
                                    .eq_ignore_ascii_case(&content_range_prefix)
                        })
                        .unwrap_or(false);
                    if !header_ok {
                        return Ok((ChunkOutcome::Fallback, used));
                    }
                    if let Some(length) = response
                        .headers()
                        .get(reqwest::header::CONTENT_LENGTH)
                        .and_then(|value| value.to_str().ok())
                        .and_then(|value| value.trim().parse::<u64>().ok())
                    {
                        if length > expected_len as u64 {
                            return Err(CliError::Io(
                                "update artifact range response exceeds expected size".into(),
                            ));
                        }
                        if length != expected_len as u64 {
                            return Ok((ChunkOutcome::Fallback, used));
                        }
                    }
                    let data = read_bounded(
                        response,
                        expected_len,
                        "update artifact range response exceeds expected size",
                    )
                    .await?;
                    if data.len() != expected_len {
                        return Ok((ChunkOutcome::Fallback, used));
                    }
                    return Ok((ChunkOutcome::Data(data), used));
                }
                if status == 200 || status == 400 || status == 405 || status == 416 || status == 501
                {
                    return Ok((ChunkOutcome::Fallback, used));
                }
                if retryable_status(status) && attempt + 1 < attempts {
                    sleep_backoff(options, attempt).await;
                    continue;
                }
                return Err(status_error(status, "update artifact"));
            }
            Err(error) => {
                if retryable_error(&error) && attempt + 1 < attempts {
                    sleep_backoff(options, attempt).await;
                    continue;
                }
                return Err(map_reqwest_error(error, "update artifact"));
            }
        }
    }
    Err(CliError::Unavailable(
        "update artifact range request failed after retries".into(),
    ))
}

async fn single_download(
    client: &reqwest::Client,
    url: &str,
    expected_size: u64,
    options: &HttpOptions,
) -> Result<(Vec<u8>, u32), CliError> {
    let attempts = options.bounded_attempts();
    let mut used = 0u32;
    for attempt in 0..attempts {
        used += 1;
        let response = client.get(url).send().await;
        match response {
            Ok(response) => {
                let status = response.status().as_u16();
                if status == 200 {
                    let data = read_bounded(
                        response,
                        expected_size as usize,
                        "update artifact exceeds manifest size",
                    )
                    .await?;
                    if data.len() as u64 != expected_size {
                        return Err(CliError::Io(
                            "update artifact size does not match manifest".into(),
                        ));
                    }
                    return Ok((data, used));
                }
                if status == 206 {
                    return Err(CliError::Io(
                        "update artifact returned an unexpected partial response".into(),
                    ));
                }
                if retryable_status(status) && attempt + 1 < attempts {
                    sleep_backoff(options, attempt).await;
                    continue;
                }
                return Err(status_error(status, "update artifact"));
            }
            Err(error) => {
                if retryable_error(&error) && attempt + 1 < attempts {
                    sleep_backoff(options, attempt).await;
                    continue;
                }
                return Err(map_reqwest_error(error, "update artifact"));
            }
        }
    }
    Err(CliError::Unavailable(
        "update artifact request failed after retries".into(),
    ))
}
