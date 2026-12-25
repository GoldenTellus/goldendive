//! `goldendive bench kpi [--dry-run]` emits an honest owner-device KPI plan/checklist.
//! It never fabricates results: every combo stays `pending_owner_device` with no measurements.
#![forbid(unsafe_code)]

use std::path::PathBuf;

use serde_json::{json, Value};

use super::report;
use crate::args::{self, split_flag};
use crate::CliError;

const REQUIRED_SAMPLES_PER_COMBO: u64 = 100;

const SIX_SEGMENTS: &[(&str, &str)] = &[
    ("voice_end_to_final", "speech end -> ASR final transcript"),
    (
        "final_to_first_instruction",
        "ASR final -> first instruction/command",
    ),
    (
        "first_instruction_to_first_input",
        "first instruction -> first input event",
    ),
    (
        "first_input_to_app_response",
        "first input -> independent app response/readback",
    ),
    (
        "app_response_to_feedback",
        "app response -> feedback to user/planner",
    ),
    (
        "feedback_to_next_instruction",
        "feedback -> next instruction when another step follows",
    ),
];

const COMBOS: &[(&str, &str, bool)] = &[
    ("full", "guide", true),
    ("full", "dry-run", true),
    ("full", "drive", false),
    ("private", "guide", true),
    ("private", "dry-run", true),
    ("private", "background", false),
    ("private", "drive", false),
];

fn segments() -> Vec<Value> {
    SIX_SEGMENTS
        .iter()
        .map(|(key, description)| {
            json!({
                "key": key,
                "description": description,
                "required_stats": ["p50_ms", "p95_ms"],
            })
        })
        .collect()
}

fn combos() -> Vec<Value> {
    let latency_fields: Vec<&str> = SIX_SEGMENTS.iter().map(|(key, _)| *key).collect();
    COMBOS
        .iter()
        .map(|(scope, mode, zero_dispatch)| {
            json!({
                "id": format!("{scope}/{mode}"),
                "scope": scope,
                "mode": mode,
                "required_samples": REQUIRED_SAMPLES_PER_COMBO,
                "recorded_samples": 0,
                "zero_dispatch_required": zero_dispatch,
                "required_latency_fields": latency_fields,
                "status": "pending_owner_device",
                "results": Value::Null,
            })
        })
        .collect()
}

pub fn build_plan() -> Value {
    let combos = combos();
    let segments = segments();
    report::with_metadata(json!({
        "schema": report::SCHEMA,
        "schema_version": report::SCHEMA_VERSION,
        "kind": "kpi_plan",
        "mode": "owner_device_required",
        "source": "acceptance_section_1_checklist",
        "simulated": false,
        "dry_run": true,
        "no_fabricated_results": true,
        "status": "pending_owner_device",
        "code": null,
        "reason": "owner-device KPI, anti-detection E2E, and pointer-check samples have not been recorded",
        "acceptance_section": "§1",
        "required_samples_per_combo": REQUIRED_SAMPLES_PER_COMBO,
        "combos": combos,
        "excluded_combos": [{
            "id": "full/background",
            "reason": "background mode acts only on a bound private target app; seven-combo split follows acceptance §1 / upstream client contract (owner to confirm if an eighth full-screen background combo is required)",
        }],
        "latency_segments": segments,
        "anti_detection_e2e": {
            "total": 32,
            "required_passed": 32,
            "status": "pending_owner_device",
            "result": null,
            "required_checks": [
                "f42_leak_zero",
                "stuck_keys_zero",
                "hardware_events_passed_gte_60",
                "orphan_press_not_stuck",
            ],
        },
        "pointer_check": {
            "required_samples_per_mode": 100,
            "modes": ["vhid_on", "vhid_off"],
            "metrics": ["median_ms", "p95_ms"],
            "report_delta": true,
            "status": "pending_owner_device",
            "result": null,
        },
        "thresholds": {
            "success_rate_min": 0.95,
            "first_action_p50_ms_max": 1000,
            "first_action_p95_ms_max": 2000,
            "ambiguous_misoperation_max": 0,
            "duplicate_dispatch_max": 0,
            "helper_ping_health_p50_ms_max": 50,
            "helper_ping_health_p95_ms_max": 150,
            "helper_ax_frame_p50_ms_max": 300,
            "helper_ax_frame_p95_ms_max": 800,
        },
        "reporting_rules": {
            "separate_offline_simulated_real": true,
            "guide_and_dry_run_zero_dispatch": true,
            "upstream_numbers_as_goldendive": false,
            "real_device_only_for_release_kpi": true,
        },
        "results_directory": "docs/benchmarks/results/",
        "template": "docs/benchmarks/results/TEMPLATE.json",
        "workflow": [
            "Run the signed test client on the owner device with an isolated config/state directory.",
            "Collect at least 100 valid real-device samples for every one of the 7 combos; keep offline/simulated runs separate.",
            "Verify guide/dry-run produced zero dispatched inputs using independent readback (not helper self-report).",
            "Report the six latency segments per combo with P50 and P95 in milliseconds.",
            "Run the 32 anti-detection E2E checks and record passed/total plus f42/stuck-key/hardware/orphan evidence.",
            "Run pointer-check with at least 100 samples per mode (vhid_on and vhid_off) and report median/P95 deltas.",
            "Record raw owner measurements under docs/benchmarks/results/ using TEMPLATE.json; do not fabricate missing values.",
        ],
        "results": [],
    }))
}

pub fn render_text(plan: &Value) -> String {
    let mut lines = vec![
        "goldendive bench kpi plan (dry-run; no results recorded)".into(),
        format!(
            "schema={} status={} acceptance={} required_samples_per_combo={}",
            plan["schema"].as_str().unwrap_or("?"),
            plan["status"].as_str().unwrap_or("?"),
            plan["acceptance_section"].as_str().unwrap_or("?"),
            plan["required_samples_per_combo"],
        ),
        format!("note: {}", plan["reason"].as_str().unwrap_or("")),
        "combos:".into(),
    ];
    if let Some(combos) = plan["combos"].as_array() {
        for combo in combos {
            lines.push(format!(
                "  - {} scope={} mode={} required_samples={} recorded={} zero_dispatch={} status={}",
                combo["id"].as_str().unwrap_or("?"),
                combo["scope"].as_str().unwrap_or("?"),
                combo["mode"].as_str().unwrap_or("?"),
                combo["required_samples"],
                combo["recorded_samples"],
                combo["zero_dispatch_required"],
                combo["status"].as_str().unwrap_or("?"),
            ));
        }
    }
    lines.push("six-segment latency fields (report P50/P95 per combo):".into());
    if let Some(segments) = plan["latency_segments"].as_array() {
        for segment in segments {
            lines.push(format!(
                "  - {}: {}",
                segment["key"].as_str().unwrap_or("?"),
                segment["description"].as_str().unwrap_or(""),
            ));
        }
    }
    lines.push(format!(
        "anti-detection E2E: {}/{} required, status={}",
        plan["anti_detection_e2e"]["required_passed"],
        plan["anti_detection_e2e"]["total"],
        plan["anti_detection_e2e"]["status"].as_str().unwrap_or("?"),
    ));
    lines.push(format!(
        "pointer-check: >= {} samples/mode ({}), metrics={}, status={}",
        plan["pointer_check"]["required_samples_per_mode"],
        plan["pointer_check"]["modes"],
        plan["pointer_check"]["metrics"],
        plan["pointer_check"]["status"].as_str().unwrap_or("?"),
    ));
    lines.push("next steps (owner device):".into());
    if let Some(workflow) = plan["workflow"].as_array() {
        for step in workflow {
            lines.push(format!("  - {}", step.as_str().unwrap_or("")));
        }
    }
    lines.join("\n")
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let mut json_out = false;
    let mut out: Option<PathBuf> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if let Some((flag, inline)) = split_flag(arg) {
            match flag {
                "--json" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--json takes no value".into()));
                    }
                    json_out = true;
                }
                "--dry-run" => {
                    if inline.is_some() {
                        return Err(CliError::InvalidArgs("--dry-run takes no value".into()));
                    }
                }
                "--out" => {
                    let value = args::option_value(args, &mut i, inline, "--out")?;
                    if value.trim().is_empty() {
                        return Err(CliError::InvalidArgs("--out must not be empty".into()));
                    }
                    out = Some(PathBuf::from(value));
                }
                other => return Err(CliError::InvalidArgs(format!("unknown flag {other}"))),
            }
        } else {
            return Err(CliError::InvalidArgs(format!("unexpected argument {arg}")));
        }
        i += 1;
    }
    let plan = build_plan();
    if let Some(path) = &out {
        report::write_out(path, &plan)?;
    }
    Ok(if json_out {
        plan.to_string()
    } else {
        render_text(&plan)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_has_seven_combos_and_no_fabricated_results() {
        let plan = build_plan();
        assert_eq!(plan["status"], "pending_owner_device");
        assert_eq!(plan["dry_run"], true);
        assert_eq!(plan["no_fabricated_results"], true);
        let combos = plan["combos"].as_array().unwrap();
        assert_eq!(combos.len(), 7);
        let ids: Vec<&str> = combos.iter().map(|c| c["id"].as_str().unwrap()).collect();
        assert!(ids.contains(&"full/guide"));
        assert!(ids.contains(&"private/background"));
        assert!(ids.contains(&"private/drive"));
        assert!(!ids.contains(&"full/background"));
        for combo in combos {
            assert_eq!(combo["required_samples"], 100);
            assert_eq!(combo["recorded_samples"], 0);
            assert_eq!(combo["status"], "pending_owner_device");
            assert!(combo["results"].is_null());
        }
        assert_eq!(plan["latency_segments"].as_array().unwrap().len(), 6);
        assert_eq!(plan["anti_detection_e2e"]["total"], 32);
        assert_eq!(plan["anti_detection_e2e"]["required_passed"], 32);
        assert_eq!(plan["pointer_check"]["required_samples_per_mode"], 100);
    }

    #[test]
    fn cli_requires_no_positionals_and_writes_plan() {
        assert!(run(&["bogus".into()]).is_err());
        assert!(run(&["--json".into(), "--dry-run".into()]).is_ok());
    }
}
