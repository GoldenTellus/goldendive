#[path = "channel_support/mod.rs"]
mod support;

use std::time::Duration;

use gd_mcp::channel::backend::BackendError;
use gd_mcp::channel::CallRequest;
use serde_json::json;
use support::*;

#[test]
fn backend_call_success_failure_and_timeout_are_structured() {
    let cfg = config();
    let (hub, backend) = backend_hub(cfg.clone(), Ok(json!({"summary": "ok"})), Duration::ZERO);
    assert_eq!(hub.backend_mode(), "wired");
    let (channel_id, handle) = attach_with_handle(&hub);
    let result = hub
        .call(CallRequest {
            channel_id: Some(channel_id.clone()),
            handle: Some(handle.clone()),
            name: "observe".into(),
            arguments: json!({"app": "Calculator"}),
            timeout_ms: Some(1000),
            run_id: Some("run-1".into()),
        })
        .unwrap();
    let gd_mcp::channel::CallResult::Completed { result, .. } = result else {
        panic!("expected completed call");
    };
    assert_eq!(result["summary"], "ok");
    let seen = backend.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].tool, "observe");
    assert_eq!(seen[0].arguments["app"], "Calculator");
    assert_eq!(seen[0].run_id.as_deref(), Some("run-1"));
    assert_eq!(seen[0].timeout, Duration::from_millis(1000));

    let (hub, _) = backend_hub(
        cfg.clone(),
        Err(BackendError::Rejected {
            code: "tool_failed",
            message: "nope".into(),
        }),
        Duration::ZERO,
    );
    let (channel_id, handle) = attach_with_handle(&hub);
    let err = hub
        .call(CallRequest {
            channel_id: Some(channel_id),
            handle: Some(handle),
            name: "observe".into(),
            arguments: json!({"app": "Calculator"}),
            timeout_ms: None,
            run_id: None,
        })
        .unwrap_err();
    assert_eq!((err.status, err.code), (502, "tool_failed"));

    let (hub, _) = backend_hub(
        cfg.clone(),
        Err(BackendError::Unavailable("down".into())),
        Duration::ZERO,
    );
    let (channel_id, handle) = attach_with_handle(&hub);
    let err = hub
        .call(CallRequest {
            channel_id: Some(channel_id),
            handle: Some(handle),
            name: "observe".into(),
            arguments: json!({"app": "Calculator"}),
            timeout_ms: None,
            run_id: None,
        })
        .unwrap_err();
    assert_eq!((err.status, err.code), (503, "channel_backend_unavailable"));

    let mut timeout_cfg = cfg.clone();
    timeout_cfg.max_call_timeout = Duration::from_millis(50);
    let (hub, _) = backend_hub(
        timeout_cfg,
        Ok(json!({"summary": "late"})),
        Duration::from_millis(300),
    );
    let (channel_id, handle) = attach_with_handle(&hub);
    let started = std::time::Instant::now();
    let err = hub
        .call(CallRequest {
            channel_id: Some(channel_id),
            handle: Some(handle),
            name: "observe".into(),
            arguments: json!({"app": "Calculator"}),
            timeout_ms: Some(20),
            run_id: None,
        })
        .unwrap_err();
    assert_eq!((err.status, err.code), (504, "channel_call_timeout"));
    assert!(started.elapsed() < Duration::from_millis(250));

    let mut small_cfg = cfg;
    small_cfg.max_result_bytes = 16;
    let (hub, _) = backend_hub(
        small_cfg,
        Ok(json!({"summary": "this result is much too large"})),
        Duration::ZERO,
    );
    let (channel_id, handle) = attach_with_handle(&hub);
    let err = hub
        .call(CallRequest {
            channel_id: Some(channel_id),
            handle: Some(handle),
            name: "observe".into(),
            arguments: json!({"app": "Calculator"}),
            timeout_ms: None,
            run_id: None,
        })
        .unwrap_err();
    assert_eq!((err.status, err.code), (502, "channel_result_too_large"));
}
