use std::sync::{Arc, Mutex};

use gd_core::{ActionPlan, CommandSink, Step};
use gd_mcp::helper_executor::HelperExecutor;
use gd_platform::{HelperReply, HelperRequest};
use gd_protocol::Mode;
use serde_json::{json, Map, Value};

fn reply(id: u64, payload: Value) -> HelperReply {
    HelperReply {
        id,
        ok: true,
        code: None,
        error: None,
        payload: payload.as_object().cloned().unwrap_or_default(),
    }
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn maps_directory_controls_and_open_folder_to_helper_ops() {
    let seen: Arc<Mutex<Vec<HelperRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = seen.clone();
    let executor = HelperExecutor::new(move |request: HelperRequest| {
        recorder.lock().unwrap().push(request.clone());
        let payload = match request.op.as_str() {
            "ax.directory" => json!({
                "app": "Finder", "directory_token": "dir_a", "rows": []
            }),
            "ax.directory.local" => json!({
                "app": "Finder", "directory_token": "dir_local-a", "rows": []
            }),
            "ax.directory.window" => json!({
                "app": "Finder", "directory_token": "dir_w", "direction": "left"
            }),
            "ax.query" | "ax.controls" => json!({
                "capture_id": "c1", "controls_table": "ui_c1", "candidates": []
            }),
            "ax.controls.table" => json!({"capture_id": "c1", "tables": []}),
            "open_folder" => json!({
                "opened": true, "effect": "unverifiable", "observed": true,
                "replay": false, "directory_status": "opened"
            }),
            _ => json!({}),
        };
        Ok(reply(request.id, payload))
    });
    let plan = ActionPlan::new(
        "p1",
        Mode::Background,
        vec![
            Step::new("s1", "ax.directory"),
            Step::new("s2", "ax.directory.local"),
            Step::new("s3", "ax.directory.window")
                .with_args(json!({"window_id": 7, "direction": "left"})),
            Step::new("s4", "ax.query"),
            Step::new("s5", "ax.controls").with_args(json!({"ordinal": 1})),
            Step::new("s6", "ax.controls.table"),
            Step::new("s7", "open_folder").with_args(json!({
                "token": "dir_a", "gesture": "double", "row": 1
            })),
        ],
    )
    .with_app("Finder");
    block_on(async {
        for step in &plan.steps {
            let receipt = executor.dispatch(&plan, step).await.unwrap();
            assert_eq!(receipt.effect, gd_core::ActionEffect::Unverifiable);
        }
    });
    let requests = seen.lock().unwrap().clone();
    let ops: Vec<&str> = requests.iter().map(|request| request.op.as_str()).collect();
    assert_eq!(
        ops,
        vec![
            "ax.directory",
            "ax.directory.local",
            "ax.directory.window",
            "ax.query",
            "ax.controls",
            "ax.controls.table",
            "open_folder"
        ]
    );
    assert_eq!(requests[2].args["window_id"], 7);
    assert_eq!(requests[2].args["direction"], "left");
    assert_eq!(requests[4].args["ordinal"], 1);
    assert_eq!(requests[6].args["token"], "dir_a");
    assert_eq!(requests[6].args["gesture"], "double");
    assert_eq!(requests[6].args["row"], 1);
    let no_token = ActionPlan::new("p2", Mode::Background, vec![Step::new("s1", "open_folder")]);
    let error = block_on(executor.dispatch(&no_token, &no_token.steps[0])).unwrap_err();
    assert_eq!(error.code, "invalid_args");
}

#[test]
fn directory_and_controls_helper_errors_translate() {
    let executor = HelperExecutor::new(|request: HelperRequest| {
        let code = match request.op.as_str() {
            "ax.directory" => "stale",
            "ax.controls" => "denied",
            "open_folder" => "needs_focus",
            _ => "permission",
        };
        Ok(HelperReply {
            id: request.id,
            ok: false,
            code: Some(code.into()),
            error: Some(format!("{code}: refusal")),
            payload: Map::new(),
        })
    });
    let plan = ActionPlan::new(
        "p1",
        Mode::Background,
        vec![
            Step::new("s1", "ax.directory"),
            Step::new("s2", "ax.controls"),
            Step::new("s3", "open_folder").with_args(json!({"token": "dir_a"})),
        ],
    )
    .with_app("Finder");
    block_on(async {
        let stale = executor.dispatch(&plan, &plan.steps[0]).await.unwrap_err();
        assert_eq!(stale.code, "helper_stale");
        let denied = executor.dispatch(&plan, &plan.steps[1]).await.unwrap_err();
        assert_eq!(denied.code, "helper_denied");
        let focus = executor.dispatch(&plan, &plan.steps[2]).await.unwrap_err();
        assert_eq!(focus.code, "helper_needs_focus");
    });
}
