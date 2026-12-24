//! JS bindings for `src/action-result.js`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

use napi_derive::napi;

pub mod js;
pub mod port;
pub mod wire;

#[allow(unused_imports)]
use serde_json::Value;

/// mimalloc: faster than the system allocator per call, and batches on all cores do not
/// serialize on it.
#[cfg(feature = "global-allocator")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}

#[allow(dead_code)]
fn run<T>(f: impl FnOnce() -> Result<T, String>) -> napi::Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result.map_err(napi::Error::from_reason),
        Err(payload) => Err(napi::Error::from_reason(format!(
            "Rust panic: {}",
            panic_message(&*payload)
        ))),
    }
}

/// `actionResult`.
#[napi(js_name = "actionResult")]
pub fn action_result(arg0: String) -> napi::Result<String> {
    crate::run(move || {
        let arg0 = crate::js::from_json(&arg0)?;
        let out = port::action_result(arg0)?;
        crate::js::to_json(&out)
    })
}

/// `fromHelperReply`.
#[napi(js_name = "fromHelperReply")]
pub fn from_helper_reply(op: String, r: String) -> napi::Result<String> {
    crate::run(move || {
        let op = crate::js::from_json(&op)?;
        let r = crate::js::from_json(&r)?;
        let out = port::from_helper_reply(op, r)?;
        crate::js::to_json(&out)
    })
}

/// `resultForStep`.
#[napi(js_name = "resultForStep")]
pub fn result_for_step(step: String, note: String, exec_result: String) -> napi::Result<String> {
    crate::run(move || {
        let step = crate::js::from_json(&step)?;
        let note = crate::js::from_json(&note)?;
        let exec_result = crate::js::from_json(&exec_result)?;
        let out = port::result_for_step(step, note, exec_result)?;
        crate::js::to_json(&out)
    })
}

/// `resultForError`.
#[napi(js_name = "resultForError")]
pub fn result_for_error(err: String, arg1: String) -> napi::Result<String> {
    crate::run(move || {
        let err = crate::js::from_json(&err)?;
        let arg1 = crate::js::from_json(&arg1)?;
        let out = port::result_for_error(err, arg1)?;
        crate::js::to_json(&out)
    })
}

/// `summarizeEffects`.
#[napi(js_name = "summarizeEffects")]
pub fn summarize_effects(events: String) -> napi::Result<String> {
    crate::run(move || {
        let events = crate::js::from_json(&events)?;
        let out = port::summarize_effects(events)?;
        crate::js::to_json(&out)
    })
}

/// `stepNote`.
#[napi(js_name = "stepNote")]
pub fn step_note(e: String) -> napi::Result<String> {
    crate::run(move || {
        let e = crate::js::from_json(&e)?;
        let out = port::step_note(e)?;
        crate::js::to_json(&out)
    })
}

// ---- the binary wire ------------------------------------------------------------------------

type WireBuffers = (
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint32Array,
);

thread_local! {
    static WIRE: std::cell::RefCell<Option<WireBuffers>> = const { std::cell::RefCell::new(None) };
    static PENDING: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Registers the argument, result and argument-length buffers `index.cjs` uses.
#[napi(js_name = "rustAnythingWireInit")]
pub fn rust_anything_wire_init(
    input: napi::bindgen_prelude::Uint8Array,
    output: napi::bindgen_prelude::Uint8Array,
    mut len: napi::bindgen_prelude::Uint32Array,
) {
    WIRE.with(|w| {
        let mut w = w.borrow_mut();
        if let Some((_, _, old)) = w.as_mut() {
            // SAFETY: the call is synchronous; JS does not touch `wLen` until it returns.
            let old = unsafe { old.as_mut() };
            if let Some(owner) = old.get_mut(1) {
                *owner = 0;
            }
        }
        // SAFETY: the call is synchronous; JS does not touch `wLen` until it returns.
        if let Some(owner) = unsafe { len.as_mut() }.get_mut(1) {
            *owner = 1;
        }
        *w = Some((input, output, len));
    });
}

/// Copies a result that did not fit into the (now larger) result buffer.
#[napi(js_name = "rustAnythingWireFlush")]
pub fn rust_anything_wire_flush() -> f64 {
    let bytes = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    WIRE.with(|w| {
        let mut w = w.borrow_mut();
        let Some((_, output, _)) = w.as_mut() else {
            return -1.0;
        };
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = bytes.len().min(out.len());
        out[..n].copy_from_slice(&bytes[..n]);
        n as f64
    })
}

/// Reads the argument bytes (`wLen[0]` of them), runs `f`, and writes its result; a negative
/// return is the size of a result that did not fit, kept for `rustAnythingWireFlush`.
fn wire_io(
    f: impl FnOnce(&mut wire::Reader, &mut wire::Writer) -> Result<(), String>,
) -> napi::Result<f64> {
    WIRE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some((input, output, len)) = guard.as_mut() else {
            return Err(napi::Error::from_reason(
                "rust-anything: the wire buffers are not registered",
            ));
        };
        let len = (len.first().copied().unwrap_or(0) as usize).min(input.len());
        let mut w = wire::Writer(SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut())));
        w.0.clear();
        let result = run(|| f(&mut wire::Reader::new(&input[..len]), &mut w));
        let keep = |w: wire::Writer| SCRATCH.with(|s| *s.borrow_mut() = w.0);
        match result {
            // A result of another shape than the TS type: JS runs the call through JSON.
            Err(e) if e.reason.starts_with(wire::MISMATCH) => {
                keep(w);
                return Ok(f64::NAN);
            }
            Err(e) => {
                keep(w);
                let mut m = wire::Writer::default();
                m.string16(&e.reason);
                // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
                let out = unsafe { output.as_mut() };
                if m.0.len() > out.len() {
                    return Err(e);
                }
                out[..m.0.len()].copy_from_slice(&m.0);
                return Ok(f64::INFINITY);
            }
            Ok(()) => {}
        }
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = w.0.len();
        if n > out.len() {
            PENDING.with(|p| *p.borrow_mut() = w.0);
            return Ok(-(n as f64));
        }
        out[..n].copy_from_slice(&w.0);
        keep(w);
        Ok(n as f64)
    })
}

static S_ACTION_RESULT_0: wire::Schema = wire::Schema::Dyn;
static S_ACTION_RESULT_OUT: wire::Schema = wire::Schema::Dyn;

/// `actionResult` over the binary wire.
#[napi(js_name = "actionResultWire")]
pub fn action_result_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let arg0: serde_json::Value = wire::read_value(r, &S_ACTION_RESULT_0)?;
        let out = &port::action_result(arg0)?;
        wire::write_value(w, out, &S_ACTION_RESULT_OUT)?;
        Ok(())
    })
}

static S_FROM_HELPER_REPLY_0: wire::Schema = wire::Schema::Dyn;
static S_FROM_HELPER_REPLY_OUT: wire::Schema = wire::Schema::Dyn;

/// `fromHelperReply` over the binary wire.
#[napi(js_name = "fromHelperReplyWire")]
pub fn from_helper_reply_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let op: serde_json::Value = wire::read_value(r, &S_FROM_HELPER_REPLY_0)?;
        let r_: Option<serde_json::Value> = wire::read_dyn_opt(r)?;
        let out = &port::from_helper_reply(op, r_)?;
        wire::write_value(w, out, &S_FROM_HELPER_REPLY_OUT)?;
        Ok(())
    })
}

static S_RESULT_FOR_STEP_0: wire::Schema = wire::Schema::Dyn;
static S_RESULT_FOR_STEP_1: wire::Schema = wire::Schema::Dyn;
static S_RESULT_FOR_STEP_2: wire::Schema = wire::Schema::Dyn;
static S_RESULT_FOR_STEP_OUT: wire::Schema = wire::Schema::Dyn;

/// `resultForStep` over the binary wire.
#[napi(js_name = "resultForStepWire")]
pub fn result_for_step_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let step: serde_json::Value = wire::read_value(r, &S_RESULT_FOR_STEP_0)?;
        let note: serde_json::Value = wire::read_value(r, &S_RESULT_FOR_STEP_1)?;
        let exec_result: serde_json::Value = wire::read_value(r, &S_RESULT_FOR_STEP_2)?;
        let out = &port::result_for_step(step, note, exec_result)?;
        wire::write_value(w, out, &S_RESULT_FOR_STEP_OUT)?;
        Ok(())
    })
}

static S_RESULT_FOR_ERROR_0: wire::Schema = wire::Schema::Dyn;
static S_RESULT_FOR_ERROR_1: wire::Schema = wire::Schema::Dyn;
static S_RESULT_FOR_ERROR_OUT: wire::Schema = wire::Schema::Dyn;

/// `resultForError` over the binary wire.
#[napi(js_name = "resultForErrorWire")]
pub fn result_for_error_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let err: serde_json::Value = wire::read_value(r, &S_RESULT_FOR_ERROR_0)?;
        let arg1: serde_json::Value = wire::read_value(r, &S_RESULT_FOR_ERROR_1)?;
        let out = &port::result_for_error(err, arg1)?;
        wire::write_value(w, out, &S_RESULT_FOR_ERROR_OUT)?;
        Ok(())
    })
}

static S_SUMMARIZE_EFFECTS_0: wire::Schema = wire::Schema::Dyn;
static S_SUMMARIZE_EFFECTS_OUT: wire::Schema = wire::Schema::Dyn;

/// `summarizeEffects` over the binary wire.
#[napi(js_name = "summarizeEffectsWire")]
pub fn summarize_effects_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let events: serde_json::Value = wire::read_value(r, &S_SUMMARIZE_EFFECTS_0)?;
        let out = &port::summarize_effects(events)?;
        wire::write_value(w, out, &S_SUMMARIZE_EFFECTS_OUT)?;
        Ok(())
    })
}

static S_STEP_NOTE_0: wire::Schema = wire::Schema::Dyn;
static S_STEP_NOTE_OUT: wire::Schema = wire::Schema::Dyn;

/// `stepNote` over the binary wire.
#[napi(js_name = "stepNoteWire")]
pub fn step_note_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let e: serde_json::Value = wire::read_value(r, &S_STEP_NOTE_0)?;
        let out = &port::step_note(e)?;
        wire::write_value(w, out, &S_STEP_NOTE_OUT)?;
        Ok(())
    })
}
