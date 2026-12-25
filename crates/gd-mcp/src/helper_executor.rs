//! `gd-core` [`Executor`] backed by the native helper JSONL protocol (C-01/C-05).
//!
//! Maps Action IR steps onto helper ops (`frame`/`hash`/`ax`/`click`/`drag`/
//! `scroll`/`type`/`key`/`act`/`quit`/`open`/`reset`) where semantically available and
//! returns a structured `unsupported_op` error otherwise. MCP-forbidden helper
//! ops ([`MCP_DENIED_HELPER_OPS`]) are refused before any transport call.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use gd_core::{
    from_helper_reply, ActionPlan, CommandSink, Condition, CoreError, CoreResult, Executor, Frame,
    FrameSource, Observation, QuerySource, Receipt, Step, Target, WaitOutcome,
};
use gd_platform::{HelperReply, HelperRequest, PlatformError};
use serde_json::{json, Map, Value};

use crate::helper_backend::{HelperCall, MCP_DENIED_HELPER_OPS};

const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(50);

mod helper_executor_ax;

/// Helper-backed executor used by the live MCP runtime.
pub struct HelperExecutor {
    call: Arc<dyn HelperCall>,
    next_id: AtomicU64,
    /// Last app seen in a frame/hash/dispatch call; used by `wait_until` because
    /// the `Executor` wait trait does not carry the target app.
    last_app: Mutex<Option<String>>,
}

impl HelperExecutor {
    pub fn new(call: impl HelperCall + 'static) -> Self {
        Self::from_arc(Arc::new(call))
    }

    pub fn from_arc(call: Arc<dyn HelperCall>) -> Self {
        Self {
            call,
            next_id: AtomicU64::new(1),
            last_app: Mutex::new(None),
        }
    }

    /// Structured helper health payload (`health` op).
    pub fn health(&self) -> CoreResult<Map<String, Value>> {
        self.request("health", Map::new())
    }

    fn note_app(&self, app: &str) {
        if let Ok(mut slot) = self.last_app.lock() {
            *slot = Some(app.to_string());
        }
    }

    fn last_app(&self) -> Option<String> {
        self.last_app.lock().ok().and_then(|slot| slot.clone())
    }

    fn request(&self, op: &str, args: Map<String, Value>) -> CoreResult<Map<String, Value>> {
        if MCP_DENIED_HELPER_OPS.contains(&op) {
            return Err(CoreError::new(
                "helper_denied",
                format!("helper op '{op}' is not available to MCP"),
            ));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut request = HelperRequest::new(id, op);
        request.args = args;
        let reply = self.call.call(request).map_err(platform_error)?;
        if reply.id != id {
            return Err(CoreError::new(
                "helper_protocol",
                "helper reply id does not match request",
            ));
        }
        if !reply.ok {
            return Err(reply_error(&reply));
        }
        Ok(reply.payload)
    }

    fn request_with_app(&self, op: &str, app: &str) -> CoreResult<Map<String, Value>> {
        self.note_app(app);
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.to_string()));
        self.request(op, args)
    }

    fn app_for(&self, plan: &ActionPlan, step: &Step) -> CoreResult<String> {
        step.args
            .get("app")
            .and_then(Value::as_str)
            .filter(|app| !app.trim().is_empty())
            .map(str::to_string)
            .or_else(|| plan.app.clone().filter(|app| !app.trim().is_empty()))
            .or_else(|| match &step.target {
                Some(Target::App { app }) if !app.trim().is_empty() => Some(app.clone()),
                _ => None,
            })
            .ok_or_else(|| CoreError::new("invalid_args", "step requires an app name"))
    }

    async fn wait_for(
        &self,
        cond: &Condition,
        timeout_ms: u64,
        baseline: Option<&str>,
    ) -> CoreResult<WaitOutcome> {
        if matches!(cond, Condition::Vision(_)) {
            return Err(CoreError::new(
                "unsupported_op",
                "vision wait conditions are not available over the helper transport",
            ));
        }
        let app = self.last_app().ok_or_else(|| {
            CoreError::new(
                "invalid_args",
                "wait condition requires an app context (run a step or frame read first)",
            )
        })?;
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let mut baseline_hash = baseline.map(str::to_string);
        loop {
            let matched = match cond {
                Condition::AxContains(needle) => {
                    let payload = self.request_with_app("ax", &app)?;
                    payload
                        .get("text")
                        .and_then(Value::as_str)
                        .is_some_and(|text| text.contains(needle))
                }
                Condition::AxAbsent(needle) => {
                    let payload = self.request_with_app("ax", &app)?;
                    payload
                        .get("text")
                        .and_then(Value::as_str)
                        .is_none_or(|text| !text.contains(needle))
                }
                Condition::ScreenChanged => {
                    let payload = self.request_with_app("hash", &app)?;
                    let hash = payload
                        .get("hash")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    match &baseline_hash {
                        Some(base) => hash != *base,
                        None => {
                            baseline_hash = Some(hash);
                            false
                        }
                    }
                }
                Condition::Vision(_) => unreachable!("vision handled above"),
            };
            if matched {
                return Ok(WaitOutcome::Matched);
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(WaitOutcome::TimedOut);
            }
            let remaining = deadline.saturating_duration_since(now);
            tokio::time::sleep(remaining.min(WAIT_POLL_INTERVAL)).await;
        }
    }

    async fn dispatch_step(&self, plan: &ActionPlan, step: &Step) -> CoreResult<Receipt> {
        if step.op == "app.open" {
            return self.dispatch_open(plan, step);
        }
        if step.op == "open_folder" || step.op == "app.open_folder" {
            return self.dispatch_open_folder(plan, step);
        }
        let app = self.app_for(plan, step)?;
        self.note_app(&app);
        if let Some(receipt) = self.dispatch_ax_extension(plan, step, &app) {
            return receipt;
        }
        match step.op.as_str() {
            "pointer.click" => {
                let args = self.click_args(plan, step, &app)?;
                let payload = self.request("click", args)?;
                Ok(receipt_from_payload(plan, step, "click", &payload))
            }
            "pointer.drag" => {
                let args = self.drag_args(plan, step, &app)?;
                let payload = self.request("drag", args)?;
                Ok(receipt_from_payload(plan, step, "drag", &payload))
            }
            "pointer.scroll" => {
                let args = self.scroll_args(plan, step, &app)?;
                let payload = self.request("scroll", args)?;
                Ok(receipt_from_payload(plan, step, "scroll", &payload))
            }
            "text.type" => {
                let text = text_arg(&step.args).ok_or_else(|| {
                    CoreError::new("invalid_args", "text.type requires a string text")
                })?;
                let mut args = Map::new();
                args.insert("app".into(), Value::String(app.clone()));
                args.insert("text".into(), Value::String(text.to_string()));
                copy_fields(&step.args, &mut args, &["route", "window", "window_id"]);
                let payload = self.request("type", args)?;
                Ok(receipt_from_payload(plan, step, "type", &payload))
            }
            "key.chord" => {
                let key = key_arg(&step.args).ok_or_else(|| {
                    CoreError::new("invalid_args", "key.chord requires a non-empty key")
                })?;
                let mut args = Map::new();
                args.insert("app".into(), Value::String(app.clone()));
                args.insert("key".into(), Value::String(key));
                copy_fields(&step.args, &mut args, &["repeat", "route", "window"]);
                let payload = self.request("key", args)?;
                Ok(receipt_from_payload(plan, step, "key", &payload))
            }
            "app.quit" => {
                let payload = self.request_with_app("quit", &app)?;
                Ok(receipt_from_payload(plan, step, "quit", &payload))
            }
            "wait.duration" => {
                let ms = wait_duration_ms(&step.args)?;
                tokio::time::sleep(Duration::from_millis(ms)).await;
                Ok(Receipt::confirmed(&plan.plan_id, &step.step_id)
                    .with_route_op("wait")
                    .with_evidence(json!({"ms": ms})))
            }
            "observe.region" => {
                let payload = self.request_with_app("ax", &app)?;
                let mut receipt = receipt_from_payload(plan, step, "ax", &payload);
                if receipt.route.is_none() {
                    receipt = receipt.with_route_op("ax");
                }
                Ok(receipt)
            }
            op if element_action(op).is_some() => {
                let mut args = element_target_args(step, &app)?;
                let action = element_action(op).unwrap_or("AXPress");
                args.insert("action".into(), Value::String(action.to_string()));
                let payload = self.request("act", args)?;
                Ok(receipt_from_payload(plan, step, "act", &payload))
            }
            other => Err(CoreError::new(
                "unsupported_op",
                format!("op '{other}' is not available through the helper transport"),
            )),
        }
    }

    fn dispatch_open(&self, plan: &ActionPlan, step: &Step) -> CoreResult<Receipt> {
        let target = open_target_arg(&step.args).ok_or_else(|| {
            CoreError::new("invalid_args", "app.open requires a non-empty string text")
        })?;
        let mut args = Map::new();
        args.insert("target".into(), Value::String(target.to_string()));
        let payload = self.request("open", args)?;
        Ok(receipt_from_payload(plan, step, "open", &payload))
    }

    fn click_args(
        &self,
        _plan: &ActionPlan,
        step: &Step,
        app: &str,
    ) -> CoreResult<Map<String, Value>> {
        let mut args = Map::new();
        args.insert("app".into(), Value::String(app.to_string()));
        copy_fields(
            &step.args,
            &mut args,
            &[
                "button",
                "count",
                "hold_ms",
                "modifiers",
                "route",
                "window",
                "window_id",
            ],
        );
        if let Some(target) = &step.target {
            apply_target(target, &mut args)?;
        } else if let Some((x, y)) = point_from_args(&step.args) {
            args.insert("x".into(), json!(x));
            args.insert("y".into(), json!(y));
        } else if let Some(inner) = flattened_object(&step.args, "click") {
            for (key, value) in inner {
                if key != "app" {
                    args.insert(key, value);
                }
            }
        } else if let Some(index) = step.args.get("index").and_then(Value::as_u64) {
            args.insert("index".into(), json!(index));
            copy_fields(&step.args, &mut args, &["capture_id", "target"]);
        } else if let Some(target) = step.args.get("target") {
            args.insert("target".into(), target.clone());
        } else {
            return Err(CoreError::new(
                "invalid_args",
                "pointer.click requires a point target or click coordinates",
            ));
        }
        Ok(args)
    }

    fn drag_args(
        &self,
        _plan: &ActionPlan,
        step: &Step,
        app: &str,
    ) -> CoreResult<Map<String, Value>> {
        let mut args = flattened_object(&step.args, "drag").unwrap_or_default();
        copy_fields(
            &step.args,
            &mut args,
            &[
                "from",
                "to",
                "steps",
                "modifiers",
                "route",
                "window",
                "window_id",
            ],
        );
        args.insert("app".into(), Value::String(app.to_string()));
        if let Some(Target::Point { x, y, .. }) = &step.target {
            args.entry("from").or_insert_with(|| json!([x, y]));
        }
        if !args.contains_key("from") || !args.contains_key("to") {
            return Err(CoreError::new(
                "invalid_args",
                "pointer.drag requires from and to points",
            ));
        }
        Ok(args)
    }

    fn scroll_args(
        &self,
        _plan: &ActionPlan,
        step: &Step,
        app: &str,
    ) -> CoreResult<Map<String, Value>> {
        let mut args = flattened_object(&step.args, "scroll").unwrap_or_default();
        copy_fields(
            &step.args,
            &mut args,
            &[
                "direction",
                "pages",
                "modifiers",
                "route",
                "window",
                "window_id",
            ],
        );
        args.insert("app".into(), Value::String(app.to_string()));
        if let Some(target) = &step.target {
            apply_target(target, &mut args)?;
        }
        if !args.contains_key("x")
            && !args.contains_key("index")
            && !args.contains_key("target")
            && !args.contains_key("capture_id")
        {
            return Err(CoreError::new(
                "invalid_args",
                "pointer.scroll requires a point or element target",
            ));
        }
        Ok(args)
    }
}

fn flattened_object(value: &Value, key: &str) -> Option<Map<String, Value>> {
    value.get(key).and_then(Value::as_object).cloned()
}

#[async_trait]
impl FrameSource for HelperExecutor {
    async fn frame(&self, app: Option<&str>) -> CoreResult<Frame> {
        let app = app.ok_or_else(|| CoreError::new("invalid_args", "frame requires an app"))?;
        let payload = self.request_with_app("frame", app)?;
        let width = u64_field(&payload, "width");
        let height = u64_field(&payload, "height");
        Ok(Frame {
            seq: u64_field(&payload, "seq") as u32,
            width: width as u32,
            height: height as u32,
            hash: payload
                .get("hash")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            capture_id: payload
                .get("capture_id")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }

    async fn hash(&self, app: Option<&str>) -> CoreResult<String> {
        let app = app.ok_or_else(|| CoreError::new("invalid_args", "hash requires an app"))?;
        let payload = self.request_with_app("hash", app)?;
        Ok(payload
            .get("hash")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string())
    }
}

#[async_trait]
impl QuerySource for HelperExecutor {
    async fn observe(&self, app: Option<&str>) -> CoreResult<Observation> {
        let app = app.ok_or_else(|| CoreError::new("invalid_args", "observe requires an app"))?;
        let payload = self.request_with_app("ax", app)?;
        Ok(Observation {
            app: app.to_string(),
            text: payload
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            frame_seq: Some(1),
        })
    }
}

#[async_trait]
impl CommandSink for HelperExecutor {
    async fn dispatch(&self, plan: &ActionPlan, step: &Step) -> CoreResult<Receipt> {
        self.dispatch_step(plan, step).await
    }

    async fn reset(&self, app: Option<&str>) {
        let mut args = Map::new();
        if let Some(app) = app {
            args.insert("app".into(), Value::String(app.to_string()));
        }
        let _ = self.request("reset", args);
    }
}

#[async_trait]
impl Executor for HelperExecutor {
    async fn wait_until(&self, cond: &Condition, timeout_ms: u64) -> CoreResult<WaitOutcome> {
        self.wait_for(cond, timeout_ms, None).await
    }

    async fn wait_until_with_baseline(
        &self,
        cond: &Condition,
        timeout_ms: u64,
        baseline: Option<&str>,
    ) -> CoreResult<WaitOutcome> {
        self.wait_for(cond, timeout_ms, baseline).await
    }

    async fn quit(&self, app: &str, _timeout_ms: u64) -> CoreResult<()> {
        self.request_with_app("quit", app).map(|_| ())
    }
}

fn apply_target(target: &Target, args: &mut Map<String, Value>) -> CoreResult<()> {
    match target {
        Target::Point { x, y, .. } => {
            args.insert("x".into(), json!(x));
            args.insert("y".into(), json!(y));
            Ok(())
        }
        Target::Element { snapshot_id, index } => {
            args.insert("index".into(), json!(index));
            let snapshot = snapshot_id.trim();
            if !snapshot.is_empty()
                && !matches!(snapshot, "ax" | "ax-latest" | "table" | "element-table")
            {
                args.insert("capture_id".into(), Value::String(snapshot.to_string()));
            }
            Ok(())
        }
        Target::Region { .. } => Err(CoreError::new(
            "invalid_args",
            "region targets are not supported for this step",
        )),
        Target::App { app } => {
            args.insert("app".into(), Value::String(app.clone()));
            Ok(())
        }
        Target::Secret { .. } => Err(CoreError::new(
            "unsupported_op",
            "secret targets are handled by dispatch_secret",
        )),
    }
}

fn element_target_args(step: &Step, app: &str) -> CoreResult<Map<String, Value>> {
    let mut args = Map::new();
    args.insert("app".into(), Value::String(app.to_string()));
    match &step.target {
        Some(Target::Element { snapshot_id, index }) => {
            args.insert("index".into(), json!(index));
            let snapshot = snapshot_id.trim();
            if !snapshot.is_empty()
                && !matches!(snapshot, "ax" | "ax-latest" | "table" | "element-table")
            {
                args.insert("capture_id".into(), Value::String(snapshot.to_string()));
            }
            Ok(args)
        }
        _ => {
            if let Some(index) = step.args.get("el").and_then(Value::as_u64) {
                args.insert("index".into(), json!(index));
                Ok(args)
            } else {
                Err(CoreError::new(
                    "invalid_args",
                    "element action requires an element target index",
                ))
            }
        }
    }
}

fn element_action(op: &str) -> Option<&'static str> {
    match op {
        "element.press" => Some("AXPress"),
        "element.confirm" => Some("AXConfirm"),
        "element.focus" => Some("AXFocus"),
        "element.cancel" => Some("AXCancel"),
        "element.open" => Some("AXOpen"),
        "element.raise" => Some("AXRaise"),
        "element.show_menu" | "element.menu" => Some("AXShowMenu"),
        "element.show_default_ui" => Some("AXShowDefaultUI"),
        "element.show_alternate_ui" => Some("AXShowAlternateUI"),
        "element.scroll_up" => Some("AXScrollUpByPage"),
        "element.scroll_down" => Some("AXScrollDownByPage"),
        "element.scroll_left" => Some("AXScrollLeftByPage"),
        "element.scroll_right" => Some("AXScrollRightByPage"),
        "element.scroll_to_visible" => Some("AXScrollToVisible"),
        _ => None,
    }
}

fn point_from_args(args: &Value) -> Option<(f32, f32)> {
    if let Some(raw) = args.get("click").or_else(|| args.get("point")) {
        if let Some(items) = raw.as_array() {
            if items.len() == 2 {
                return Some((items[0].as_f64()? as f32, items[1].as_f64()? as f32));
            }
        }
        if let Some(object) = raw.as_object() {
            return Some((
                object.get("x")?.as_f64()? as f32,
                object.get("y")?.as_f64()? as f32,
            ));
        }
    }
    if let (Some(x), Some(y)) = (
        args.get("x").and_then(Value::as_f64),
        args.get("y").and_then(Value::as_f64),
    ) {
        return Some((x as f32, y as f32));
    }
    None
}

fn open_target_arg(args: &Value) -> Option<&str> {
    args.get("text")
        .and_then(Value::as_str)
        .or_else(|| args.get("target").and_then(Value::as_str))
        .map(str::trim)
        .filter(|target| !target.is_empty())
}

fn text_arg(args: &Value) -> Option<&str> {
    args.get("text")
        .and_then(Value::as_str)
        .or_else(|| args.get("type").and_then(Value::as_str))
        .filter(|text| !text.is_empty())
}

fn key_arg(args: &Value) -> Option<String> {
    if let Some(key) = args.get("key").and_then(Value::as_str) {
        if !key.trim().is_empty() {
            return Some(key.to_string());
        }
    }
    if let Some(key) = args.get("press").and_then(Value::as_str) {
        if !key.trim().is_empty() {
            return Some(key.to_string());
        }
    }
    let keys = args.get("keys").and_then(Value::as_array)?;
    let parts: Vec<&str> = keys
        .iter()
        .filter_map(Value::as_str)
        .filter(|key| !key.trim().is_empty())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("+"))
    }
}

fn wait_duration_ms(args: &Value) -> CoreResult<u64> {
    let ms = args
        .get("ms")
        .or_else(|| args.get("duration_ms"))
        .and_then(Value::as_f64)
        .filter(|ms| ms.is_finite() && *ms >= 0.0)
        .ok_or_else(|| CoreError::new("invalid_args", "wait.duration requires ms"))?;
    Ok(ms as u64)
}

fn copy_fields(source: &Value, target: &mut Map<String, Value>, keys: &[&str]) {
    for key in keys {
        if let Some(value) = source.get(*key) {
            target.insert((*key).to_string(), value.clone());
        }
    }
}

fn u64_field(map: &Map<String, Value>, key: &str) -> u64 {
    map.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn receipt_from_payload(
    plan: &ActionPlan,
    step: &Step,
    helper_op: &str,
    payload: &Map<String, Value>,
) -> Receipt {
    let value = Value::Object(payload.clone());
    let action = from_helper_reply(helper_op, &value);
    Receipt::from_action_result(&plan.plan_id, &step.step_id, &action)
}

fn platform_error(error: PlatformError) -> CoreError {
    match error {
        PlatformError::Io(message) => CoreError::new(
            "capability_unavailable",
            format!("helper unavailable: {}", sanitize(&message)),
        ),
        PlatformError::Protocol(message) => CoreError::new("helper_protocol", sanitize(&message)),
        PlatformError::Auth(message) => CoreError::new("helper_auth_failed", sanitize(&message)),
        PlatformError::Timeout => CoreError::new("helper_timeout", "helper request timed out"),
    }
}

fn reply_error(reply: &HelperReply) -> CoreError {
    let code = match reply.code.as_deref() {
        Some("auth_failed") => "helper_auth_failed",
        Some("timeout") => "helper_timeout",
        Some("permission") => "helper_permission",
        Some("needs_focus") => "helper_needs_focus",
        Some("unsupported" | "unimplemented") => "unsupported",
        Some("denied") => "helper_denied",
        Some("busy") => "helper_busy",
        Some("stale") => "helper_stale",
        Some("not_found") => "helper_not_found",
        Some("ambiguous") => "helper_ambiguous",
        Some("screen_locked") => "helper_screen_locked",
        Some("invalid_args") => "invalid_args",
        Some("protocol") => "helper_protocol",
        Some("failed") => "helper_failed",
        _ => "helper_error",
    };
    let message = reply
        .error
        .as_deref()
        .or(reply.code.as_deref())
        .unwrap_or("helper request failed");
    CoreError::new(code, sanitize(message))
}

fn sanitize(message: &str) -> String {
    message
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use gd_core::{ActionPlan, CoordSpace, Step, Target};
    use gd_platform::HelperReply;
    use gd_protocol::Mode;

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
    fn denied_helper_ops_never_reach_transport() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorder = seen.clone();
        let executor = HelperExecutor::new(move |request: HelperRequest| {
            recorder.lock().unwrap().push(request.clone());
            Ok(reply(request.id, json!({"pid": 1})))
        });
        for op in MCP_DENIED_HELPER_OPS {
            let error = executor.request(op, Map::new()).unwrap_err();
            assert_eq!(error.code, "helper_denied", "{op}");
        }
        assert!(seen.lock().unwrap().is_empty());
        assert_eq!(executor.health().unwrap()["pid"], 1);
        let seen_ops: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|request| request.op.clone())
            .collect();
        assert_eq!(seen_ops, vec!["health"]);
    }

    #[test]
    fn maps_click_type_key_and_frame_to_helper_ops() {
        let seen: Arc<Mutex<Vec<HelperRequest>>> = Arc::new(Mutex::new(Vec::new()));
        let recorder = seen.clone();
        let executor = HelperExecutor::new(move |request: HelperRequest| {
            recorder.lock().unwrap().push(request.clone());
            let payload = match request.op.as_str() {
                "frame" => json!({"width": 1000, "height": 500, "hash": "h1"}),
                "hash" => json!({"hash": "h1"}),
                "click" => json!({"effect": "unverifiable", "route": "pid-events"}),
                "type" => json!({"effect": "confirmed", "verified": true}),
                "key" => json!({"effect": "unverifiable"}),
                _ => json!({}),
            };
            Ok(reply(request.id, payload))
        });
        let plan = ActionPlan::new(
            "p1",
            Mode::Background,
            vec![
                Step::new("s1", "pointer.click").with_target(Target::Point {
                    x: 10.0,
                    y: 20.0,
                    space: CoordSpace::Px,
                }),
                Step::new("s2", "text.type").with_args(json!({"type": "hi"})),
                Step::new("s3", "key.chord").with_args(json!({"key": "a"})),
            ],
        )
        .with_app("Safari");
        block_on(async {
            let frame = executor.frame(Some("Safari")).await.unwrap();
            assert_eq!((frame.width, frame.height), (1000, 500));
            assert_eq!(frame.hash, "h1");
            assert_eq!(executor.hash(Some("Safari")).await.unwrap(), "h1");
            let click = executor.dispatch(&plan, &plan.steps[0]).await.unwrap();
            assert_eq!(click.effect, gd_core::ActionEffect::Unverifiable);
            let typed = executor.dispatch(&plan, &plan.steps[1]).await.unwrap();
            assert_eq!(typed.effect, gd_core::ActionEffect::Confirmed);
            let keyed = executor.dispatch(&plan, &plan.steps[2]).await.unwrap();
            assert_eq!(keyed.effect, gd_core::ActionEffect::Unverifiable);
        });
        let requests = seen.lock().unwrap().clone();
        let ops: Vec<&str> = requests.iter().map(|request| request.op.as_str()).collect();
        assert_eq!(ops, vec!["frame", "hash", "click", "type", "key"]);
        let click = requests
            .iter()
            .find(|request| request.op == "click")
            .unwrap();
        assert_eq!(click.args["app"], "Safari");
        assert_eq!(click.args["x"], 10.0);
        assert_eq!(click.args["y"], 20.0);
        let typed = requests
            .iter()
            .find(|request| request.op == "type")
            .unwrap();
        assert_eq!(typed.args["text"], "hi");
        let keyed = requests.iter().find(|request| request.op == "key").unwrap();
        assert_eq!(keyed.args["key"], "a");
    }

    #[test]
    fn unsupported_ops_and_errors_are_structured() {
        let executor =
            HelperExecutor::new(|request: HelperRequest| Ok(reply(request.id, json!({}))));
        let plan = ActionPlan::new(
            "p1",
            Mode::Background,
            vec![Step::new("s1", "pointer.move").with_args(json!({"x": 1, "y": 2}))],
        )
        .with_app("Safari");
        let error = block_on(executor.dispatch(&plan, &plan.steps[0])).unwrap_err();
        assert_eq!(error.code, "unsupported_op");
        let error =
            block_on(executor.wait_until(&Condition::Vision("dialog".into()), 50)).unwrap_err();
        assert_eq!(error.code, "unsupported_op");
        let no_context =
            HelperExecutor::new(|request: HelperRequest| Ok(reply(request.id, json!({}))));
        let error =
            block_on(no_context.wait_until(&Condition::AxContains("x".into()), 50)).unwrap_err();
        assert_eq!(error.code, "invalid_args");

        let denied = HelperExecutor::new(|request: HelperRequest| {
            Ok(HelperReply {
                id: request.id,
                ok: false,
                code: Some("permission".into()),
                error: Some("permission denied".into()),
                payload: Map::new(),
            })
        });
        let error = denied.health().unwrap_err();
        assert_eq!(error.code, "helper_permission");

        let unavailable = HelperExecutor::new(|_request: HelperRequest| {
            Err(PlatformError::Io("connect: refused".into()))
        });
        let error = unavailable.health().unwrap_err();
        assert_eq!(error.code, "capability_unavailable");
    }

    #[test]
    fn wait_condition_polls_ax_and_honors_timeout() {
        let ax = Arc::new(Mutex::new(VecDeque::from([
            "loading".to_string(),
            "Saved".to_string(),
        ])));
        let ax_server = ax.clone();
        let executor = HelperExecutor::new(move |request: HelperRequest| {
            let payload = match request.op.as_str() {
                "frame" => json!({"width": 100, "height": 100, "hash": "h1"}),
                "ax" => {
                    let text = ax_server
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or_else(|| "Saved".into());
                    json!({"text": text})
                }
                _ => json!({}),
            };
            Ok(reply(request.id, payload))
        });
        let outcome = block_on(async {
            let _ = executor.frame(Some("Safari")).await.unwrap();
            executor
                .wait_until(&Condition::AxContains("Saved".into()), 500)
                .await
                .unwrap()
        });
        assert_eq!(outcome, WaitOutcome::Matched);

        let slow = HelperExecutor::new(|request: HelperRequest| {
            let payload = match request.op.as_str() {
                "frame" => json!({"width": 100, "height": 100, "hash": "h1"}),
                "ax" => json!({"text": "loading"}),
                _ => json!({}),
            };
            Ok(reply(request.id, payload))
        });
        let outcome = block_on(async {
            let _ = slow.frame(Some("Safari")).await.unwrap();
            slow.wait_until(&Condition::AxContains("Saved".into()), 0)
                .await
                .unwrap()
        });
        assert_eq!(outcome, WaitOutcome::TimedOut);
    }

    #[test]
    fn maps_open_step_to_helper_op_and_maps_receipt() {
        let seen: Arc<Mutex<Vec<HelperRequest>>> = Arc::new(Mutex::new(Vec::new()));
        let recorder = seen.clone();
        let executor = HelperExecutor::new(move |request: HelperRequest| {
            recorder.lock().unwrap().push(request.clone());
            let payload = match request.op.as_str() {
                "open" => {
                    let target = request.args.get("target").and_then(Value::as_str);
                    if target.is_some_and(|target| target.starts_with("http")) {
                        json!({
                            "opened": true,
                            "kind": "url",
                            "target": target.unwrap_or_default(),
                            "verified": true
                        })
                    } else {
                        json!({"opened": true, "kind": "app", "pid": 123})
                    }
                }
                _ => json!({}),
            };
            Ok(reply(request.id, payload))
        });
        // app.open must not require an app context when the plan has none.
        let plan = ActionPlan::new(
            "p1",
            Mode::Background,
            vec![
                Step::new("s1", "app.open").with_args(json!({"text": "https://example.org"})),
                Step::new("s2", "app.open").with_args(json!({"text": "Safari"})),
            ],
        );
        block_on(async {
            let web = executor.dispatch(&plan, &plan.steps[0]).await.unwrap();
            assert_eq!(web.effect, gd_core::ActionEffect::Confirmed);
            let app = executor.dispatch(&plan, &plan.steps[1]).await.unwrap();
            assert_eq!(app.effect, gd_core::ActionEffect::Unverifiable);
        });
        let requests = seen.lock().unwrap().clone();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].op, "open");
        assert_eq!(requests[0].args["target"], "https://example.org");
        assert_eq!(requests[1].op, "open");
        assert_eq!(requests[1].args["target"], "Safari");
    }

    #[test]
    fn open_step_validates_target_and_propagates_scheme_refusal() {
        let unused = HelperExecutor::new(|_request: HelperRequest| {
            Err(PlatformError::Io("unexpected helper call".into()))
        });
        let plan = ActionPlan::new(
            "p1",
            Mode::Background,
            vec![
                Step::new("s1", "app.open").with_args(json!({"text": "   "})),
                Step::new("s2", "app.open").with_args(json!({})),
            ],
        );
        for step in &plan.steps {
            let error = block_on(unused.dispatch(&plan, step)).unwrap_err();
            assert_eq!(error.code, "invalid_args");
        }

        let refused = HelperExecutor::new(|request: HelperRequest| {
            Ok(HelperReply {
                id: request.id,
                ok: false,
                code: Some("denied".into()),
                error: Some(
                    "denied: open_scheme_refused: use an HTTP or HTTPS link or a mailto draft"
                        .into(),
                ),
                payload: Map::new(),
            })
        });
        let plan = ActionPlan::new(
            "p2",
            Mode::Background,
            vec![Step::new("s1", "app.open").with_args(json!({"text": "file:///tmp/x"}))],
        );
        let error = block_on(refused.dispatch(&plan, &plan.steps[0])).unwrap_err();
        assert_eq!(error.code, "helper_denied");
        assert!(
            error.message.contains("open_scheme_refused"),
            "{}",
            error.message
        );
    }
}
