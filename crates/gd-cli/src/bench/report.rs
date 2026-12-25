//! Versioned bench report schema, metadata, JSON/text rendering and safe file output.
#![forbid(unsafe_code)]

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::stats::{self, Stats};
use crate::CliError;

pub const SCHEMA: &str = "goldendive.bench.v1";
pub const SCHEMA_VERSION: u32 = 1;

/// One measured operation (or a skipped/unavailable placeholder).
#[derive(Debug, Clone)]
pub struct OpResult {
    pub op: String,
    pub status: String,
    pub samples_ms: Vec<f64>,
    pub stats: Option<Stats>,
    pub code: Option<String>,
    pub reason: Option<String>,
}

impl OpResult {
    pub fn ok(op: impl Into<String>, samples_ms: Vec<f64>) -> Self {
        let stats = stats::compute(&samples_ms);
        let status = if stats.is_some() { "ok" } else { "skipped" };
        Self {
            op: op.into(),
            status: status.into(),
            samples_ms,
            stats,
            code: None,
            reason: None,
        }
    }

    pub fn partial(
        op: impl Into<String>,
        samples_ms: Vec<f64>,
        code: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        let stats = stats::compute(&samples_ms);
        let status = if stats.is_some() {
            "partial"
        } else {
            "skipped"
        };
        Self {
            op: op.into(),
            status: status.into(),
            samples_ms,
            stats,
            code: Some(code.into()),
            reason: Some(reason.into()),
        }
    }

    pub fn skipped(
        op: impl Into<String>,
        code: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            op: op.into(),
            status: "skipped".into(),
            samples_ms: Vec::new(),
            stats: None,
            code: Some(code.into()),
            reason: Some(reason.into()),
        }
    }

    pub fn to_json(&self) -> Value {
        let stats = self.stats;
        json!({
            "op": self.op,
            "status": self.status,
            "count": stats.map(|s| s.count).unwrap_or(0),
            "min_ms": stats.map(|s| s.min_ms),
            "median_ms": stats.map(|s| s.median_ms),
            "p50_ms": stats.map(|s| s.p50_ms),
            "p95_ms": stats.map(|s| s.p95_ms),
            "max_ms": stats.map(|s| s.max_ms),
            "samples_ms": self.samples_ms,
            "code": self.code,
            "reason": self.reason,
        })
    }
}

/// Machine/version/timestamp metadata common to every report (never secrets).
pub fn metadata_json() -> Value {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    json!({
        "timestamp": utc_timestamp_from_secs(since_epoch.as_secs()),
        "timestamp_unix_ms": since_epoch.as_millis() as u64,
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": gd_protocol::PROTOCOL_ID,
        "machine": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "cpu_count": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
        },
    })
}

/// Merge metadata fields into a report object.
pub fn with_metadata(mut report: Value) -> Value {
    if let (Some(target), Some(meta)) = (report.as_object_mut(), metadata_json().as_object()) {
        for (key, value) in meta {
            target.insert(key.clone(), value.clone());
        }
    }
    report
}

/// Replace an auth token value in free-form text before reporting it.
pub fn sanitize(text: &str, token: Option<&str>) -> String {
    match token.filter(|value| !value.is_empty()) {
        Some(token) => text.replace(token, "[REDACTED]"),
        None => text.to_string(),
    }
}

pub fn render_bench_text(report: &Value) -> String {
    let field = |key: &str| report.get(key).cloned().unwrap_or(Value::Null);
    let simulated = field("simulated").as_bool().unwrap_or(false);
    let mut lines = vec![format!(
        "bench schema={} kind={} mode={} status={} simulated={} version={} platform={} arch={} timestamp={} reps={} warmup={}",
        field("schema").as_str().unwrap_or("?"),
        field("kind").as_str().unwrap_or("?"),
        field("mode").as_str().unwrap_or("?"),
        field("status").as_str().unwrap_or("?"),
        simulated,
        field("version").as_str().unwrap_or("?"),
        field("platform").as_str().unwrap_or("?"),
        field("arch").as_str().unwrap_or("?"),
        field("timestamp").as_str().unwrap_or("?"),
        field("reps"),
        field("warmup"),
    )];
    if let (Some(code), Some(reason)) = (field("code").as_str(), field("reason").as_str()) {
        lines.push(format!("code={code} reason={reason}"));
    }
    if simulated {
        lines.push("label=offline/simulated (not real device or helper measurements)".into());
    }
    lines.push("op\tstatus\tcount\tmin_ms\tmedian_ms\tp50_ms\tp95_ms\tmax_ms\tcode\treason".into());
    if let Some(results) = report.get("results").and_then(Value::as_array) {
        for result in results {
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                result["op"].as_str().unwrap_or("-"),
                result["status"].as_str().unwrap_or("-"),
                result["count"],
                number_cell(result.get("min_ms")),
                number_cell(result.get("median_ms")),
                number_cell(result.get("p50_ms")),
                number_cell(result.get("p95_ms")),
                number_cell(result.get("max_ms")),
                result["code"].as_str().unwrap_or("-"),
                result["reason"].as_str().unwrap_or("-"),
            ));
        }
    }
    if let Some(totals) = report.get("totals").and_then(Value::as_object) {
        lines.push(format!(
            "measurements={} measured_ops={} skipped_ops={}",
            totals.get("measurements").unwrap_or(&Value::Null),
            totals.get("measured_ops").unwrap_or(&Value::Null),
            totals.get("skipped_ops").unwrap_or(&Value::Null),
        ));
    }
    lines.join("\n")
}

fn number_cell(value: Option<&Value>) -> String {
    match value.and_then(Value::as_f64) {
        Some(number) => format!("{number:.3}"),
        None => "-".into(),
    }
}

pub fn write_out(path: &Path, report: &Value) -> Result<(), CliError> {
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| CliError::Io(format!("serialize bench report: {e}")))?;
    std::fs::write(path, format!("{json}\n"))
        .map_err(|e| CliError::Io(format!("write {}: {e}", path.display())))
}

/// UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) from Unix seconds without external dependencies.
pub fn utc_timestamp_from_secs(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_timestamp_formats_known_epochs() {
        assert_eq!(utc_timestamp_from_secs(0), "1970-01-01T00:00:00Z");
        assert_eq!(
            utc_timestamp_from_secs(1_700_000_000),
            "2023-11-14T22:13:20Z"
        );
    }

    #[test]
    fn sanitize_removes_only_token_values() {
        assert_eq!(
            sanitize("auth_failed: bad token secret-123", Some("secret-123")),
            "auth_failed: bad token [REDACTED]"
        );
        assert_eq!(sanitize("plain error", Some("")), "plain error");
        assert_eq!(sanitize("plain error", None), "plain error");
    }

    #[test]
    fn op_result_json_uses_nulls_for_skipped_and_numbers_for_ok() {
        let skipped = OpResult::skipped("ping", "io", "missing").to_json();
        assert_eq!(skipped["count"], 0);
        assert!(skipped["min_ms"].is_null());
        assert_eq!(skipped["code"], "io");
        let ok = OpResult::ok("ping", vec![1.0, 2.0, 3.0]).to_json();
        assert_eq!(ok["count"], 3);
        assert_eq!(ok["median_ms"], 2.0);
        assert_eq!(ok["p50_ms"], 2.0);
        assert_eq!(ok["p95_ms"], 2.9);
    }
}
