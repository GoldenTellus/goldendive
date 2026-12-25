//! Offline/simulated benchmark: deterministic `FakeExecutor` plan loop with real wall-clock timings.
//! Clearly labelled `offline/simulated`; never mixed with real helper or owner-device numbers.
#![forbid(unsafe_code)]

use std::time::Instant;

use gd_core::{ActionPlan, CoordSpace, Engine, FakeExecutor, Step, Target};
use gd_protocol::Mode;
use serde_json::{json, Value};

use super::report::{self, OpResult};

pub const BENCH_PLAN_ID: &str = "bench-offline";
pub const BENCH_OP: &str = "fake_executor.plan";

pub struct OfflineOptions {
    pub reps: usize,
    pub warmup: usize,
}

pub struct OfflineOutcome {
    pub report: Value,
    pub measured: usize,
}

fn bench_plan() -> ActionPlan {
    let click = Step::new("s1", "pointer.click").with_target(Target::Point {
        x: 10.0,
        y: 20.0,
        space: CoordSpace::Px,
    });
    let type_step = Step::new("s2", "type");
    let click_again = Step::new("s3", "pointer.click").with_target(Target::Point {
        x: 30.0,
        y: 40.0,
        space: CoordSpace::Px,
    });
    ActionPlan::new(
        BENCH_PLAN_ID,
        Mode::Background,
        vec![click, type_step, click_again],
    )
    .with_app("GoldendiveBench")
}

fn run_once(runtime: &tokio::runtime::Runtime, plan: &ActionPlan) -> Result<f64, (String, String)> {
    let executor = FakeExecutor::new();
    let started = Instant::now();
    let outcome = runtime
        .block_on(Engine::run(plan, &executor))
        .map_err(|error| (error.code.to_string(), error.message))?;
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    if outcome.steps_run != plan.steps.len()
        || outcome.timed_out
        || outcome.aborted
        || outcome.receipts.iter().any(|receipt| !receipt.ok)
    {
        return Err((
            "fake_executor_refused".into(),
            format!(
                "plan did not complete cleanly: steps_run={} receipts={}",
                outcome.steps_run,
                outcome.receipts.len()
            ),
        ));
    }
    Ok(elapsed_ms)
}

fn result_for(samples: Vec<f64>, failure: Option<(String, String)>) -> OpResult {
    match failure {
        Some((code, reason)) if samples.is_empty() => OpResult::skipped(BENCH_OP, code, reason),
        Some((code, reason)) => OpResult::partial(BENCH_OP, samples, code, reason),
        None => OpResult::ok(BENCH_OP, samples),
    }
}

pub fn benchmark(opts: &OfflineOptions) -> OfflineOutcome {
    let plan = bench_plan();
    let mut samples: Vec<f64> = Vec::new();
    let mut failure: Option<(String, String)> = None;
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Err(error) => {
            failure = Some((
                "runtime_unavailable".into(),
                format!("cannot build benchmark runtime: {error}"),
            ));
        }
        Ok(runtime) => {
            let mut failed = false;
            for _ in 0..opts.warmup {
                if let Err(error) = run_once(&runtime, &plan) {
                    failure = Some(error);
                    failed = true;
                    break;
                }
            }
            if !failed {
                for _ in 0..opts.reps {
                    match run_once(&runtime, &plan) {
                        Ok(ms) => samples.push(ms),
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
            }
        }
    }
    let result = result_for(samples, failure);
    let measurements = result.stats.map(|stats| stats.count).unwrap_or(0);
    let status = if measurements == 0 {
        "unavailable"
    } else if result.status == "partial" {
        "partial"
    } else {
        "ok"
    };
    let (code, reason) = if result.status == "ok" {
        (None, None)
    } else {
        (result.code.clone(), result.reason.clone())
    };
    let report = report::with_metadata(json!({
        "schema": report::SCHEMA,
        "schema_version": report::SCHEMA_VERSION,
        "kind": "offline_fake_executor",
        "mode": "offline/simulated",
        "source": "simulated",
        "simulated": true,
        "label": "offline/simulated (FakeExecutor; not real device or helper measurements)",
        "status": status,
        "code": code,
        "reason": reason,
        "reps": opts.reps,
        "warmup": opts.warmup,
        "parameters": {
            "executor": "gd_core::FakeExecutor",
            "plan_id": BENCH_PLAN_ID,
            "steps_per_rep": plan.steps.len(),
            "step_ops": plan.steps.iter().map(|step| step.op.clone()).collect::<Vec<_>>(),
            "mode": "background",
            "measurement": "client wall-clock Engine::run loop (real timings for simulated work)",
        },
        "results": [result.to_json()],
        "totals": {
            "measurements": measurements,
            "measured_ops": usize::from(measurements > 0),
            "skipped_ops": usize::from(measurements == 0),
        },
    }));
    OfflineOutcome {
        report,
        measured: measurements,
    }
}
