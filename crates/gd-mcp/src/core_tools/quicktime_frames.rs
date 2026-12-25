//! `core.quicktime` `sample_frames` (with merged `find_color`) + readback.
use serde_json::{json, Map, Value};

use super::args::{
    check_keys, normalize_hex_color, optional_bool, optional_integer, optional_number,
};
use super::error::{invalid, parse_json_output, readback_failed};
use super::quicktime::MAX_SECONDS;
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const DEFAULT_COUNT: i64 = 16;
const MIN_COUNT: i64 = 4;
const MAX_COUNT: i64 = 25;
const DEFAULT_TOLERANCE: i64 = 40;

const SAMPLE_SCRIPT: &str = r#"ObjC.import('AVFoundation');
ObjC.import('Foundation');
function run(argv) {
  try {
    var app = Application('QuickTime Player');
    if (!app.documents || app.documents.length === 0) { return JSON.stringify({ok:false,error:'no_document'}); }
    var doc = app.documents[0];
    var path = String(doc.path() || '');
    if (!path) { return JSON.stringify({ok:false,error:'no_document'}); }
    if (argv[3] === 'true') { doc.pause(); }
    var asset = $.AVURLAsset.URLAssetWithURL($.NSURL.fileURLWithPath(path));
    if (!asset) { return JSON.stringify({ok:false,error:'unsupported'}); }
    var duration = Number($.CMTimeGetSeconds(asset.duration));
    var start = Number(argv[0]);
    var end = argv[1] ? Number(argv[1]) : duration;
    var count = Number(argv[2]);
    if (end > duration) { end = duration; }
    var gen = $.AVAssetImageGenerator.assetImageGeneratorWithAsset(asset);
    gen.appliesPreferredTrackTransform = true;
    var target = null;
    if (argv[4]) {
      var hex = argv[4].replace('#', '');
      target = [parseInt(hex.substring(0,2),16), parseInt(hex.substring(2,4),16), parseInt(hex.substring(4,6),16)];
    }
    var tolerance = Number(argv[5]);
    var frames = [];
    var found = null;
    for (var i = 0; i < count; i++) {
      var t = count > 1 ? start + (end - start) * i / (count - 1) : start;
      if (t > end) { t = end; }
      var image = null;
      try { image = gen.copyCGImageAtTimeActualTimeError($.CMTimeMakeWithSeconds(t, 600), null, null); } catch (e) { image = null; }
      var frame = {index:i, time:Number(t), sampled:!!image};
      if (image && target) {
        try {
          var rep = $.NSBitmapImageRep.alloc.initWithCGImage(image);
          var c = rep.colorAtX(rep.pixelsWide() / 2, rep.pixelsHigh() / 2);
          var rgb = [Math.round(Number(c.redComponent) * 255), Math.round(Number(c.greenComponent) * 255), Math.round(Number(c.blueComponent) * 255)];
          frame.color = rgb;
          var dist = Math.sqrt(Math.pow(rgb[0]-target[0],2)+Math.pow(rgb[1]-target[1],2)+Math.pow(rgb[2]-target[2],2));
          if (!found && dist <= tolerance) { found = {matched:true, frame_index:i, time:Number(t), color:rgb}; }
        } catch (e) {}
      }
      frames.push(frame);
    }
    var findColor = target ? (found || {matched:false}) : null;
    return JSON.stringify({ok:true, duration:duration, frames:frames, find_color:findColor});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

struct FindColor {
    color: String,
    tolerance: i64,
}

pub(crate) fn sample_frames(
    exec: &CoreToolsExecutor,
    input: &Map<String, Value>,
) -> Result<Value, ToolError> {
    check_keys(
        input,
        &[
            "action",
            "start",
            "end",
            "count",
            "pause",
            "find_color",
            "color",
        ],
    )?;
    let start = optional_number(input, "start", 0.0, MAX_SECONDS)?.unwrap_or(0.0);
    let end = optional_number(input, "end", 0.0, MAX_SECONDS)?;
    let count = optional_integer(input, "count", MIN_COUNT, MAX_COUNT)?.unwrap_or(DEFAULT_COUNT);
    let pause = optional_bool(input, "pause")?.unwrap_or(false);
    if let Some(end) = end {
        if end <= start {
            return Err(invalid("input.end: must be greater than input.start"));
        }
    }
    let find_color = parse_find_color(input)?;
    let argv = vec![
        start.to_string(),
        end.map(|value| value.to_string()).unwrap_or_default(),
        count.to_string(),
        pause.to_string(),
        find_color
            .as_ref()
            .map(|color| color.color.clone())
            .unwrap_or_default(),
        find_color
            .as_ref()
            .map(|color| color.tolerance.to_string())
            .unwrap_or_default(),
    ];
    let output = exec.run_jxa(SAMPLE_SCRIPT, &argv, CoreToolsExecutor::long_timeout_ms())?;
    let payload = parse_json_output(&output, "core.quicktime sample_frames")?;
    let duration = payload.get("duration").and_then(Value::as_f64);
    let resolved_end = end.or(duration);
    let frames = payload
        .get("frames")
        .and_then(Value::as_array)
        .ok_or_else(|| readback_failed("sample_frames readback returned no frames"))?;
    if frames.len() != count as usize {
        return Err(readback_failed(format!(
            "sample_frames readback returned {} of {count} frames",
            frames.len()
        )));
    }
    let upper = resolved_end.unwrap_or(MAX_SECONDS);
    for frame in frames {
        let time = frame
            .get("time")
            .and_then(Value::as_f64)
            .filter(|time| time.is_finite())
            .ok_or_else(|| readback_failed("sample_frames readback frame has no time"))?;
        if time < start - 0.01 || time > upper + 0.01 {
            return Err(readback_failed(
                "sample_frames readback frame time is outside the requested range",
            ));
        }
        if frame.get("sampled").and_then(Value::as_bool) != Some(true) {
            return Err(readback_failed(
                "sample_frames readback could not sample every requested frame",
            ));
        }
    }
    let find_value = payload.get("find_color").cloned().unwrap_or(Value::Null);
    let mut find_verified = false;
    if find_color.is_some() {
        let object = find_value
            .as_object()
            .ok_or_else(|| readback_failed("sample_frames readback has no find_color result"))?;
        let matched = object
            .get("matched")
            .and_then(Value::as_bool)
            .ok_or_else(|| {
                readback_failed("sample_frames find_color result has no matched flag")
            })?;
        if matched {
            let index = object
                .get("frame_index")
                .and_then(Value::as_i64)
                .filter(|index| *index >= 0 && *index < count)
                .ok_or_else(|| readback_failed("find_color frame_index is out of range"))?;
            let _ = index;
        }
        find_verified = true;
    }
    let end_json = resolved_end.map_or(Value::Null, |value| json!(value));
    let mut value = result_value(
        "core.quicktime",
        "quicktime",
        "sample_frames",
        format!("sampled {count} frame(s)"),
        json!({
            "frames_requested": count,
            "frames_returned": frames.len(),
            "times_verified": true,
            "find_color_verified": find_verified,
            "verified": true,
        }),
    );
    value["start"] = json!(start);
    value["end"] = end_json;
    value["count"] = json!(count);
    value["pause"] = json!(pause);
    value["duration"] = json!(duration);
    value["frames"] = Value::Array(frames.clone());
    value["find_color"] = find_value;
    Ok(value)
}

fn parse_find_color(input: &Map<String, Value>) -> Result<Option<FindColor>, ToolError> {
    let value = match (input.get("find_color"), input.get("color")) {
        (Some(_), Some(_)) => {
            return Err(invalid(
                "input.find_color: cannot combine find_color and color",
            ))
        }
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    };
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => Ok(Some(FindColor {
            color: normalize_hex_color(raw, "input.find_color")?,
            tolerance: DEFAULT_TOLERANCE,
        })),
        Some(Value::Object(object)) => {
            if let Some(key) = object
                .keys()
                .find(|key| !matches!(key.as_str(), "color" | "tolerance"))
            {
                return Err(invalid(format!("input.find_color.{key}: unknown field")));
            }
            let raw = object
                .get("color")
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("input.find_color.color: expected a string"))?;
            let color = normalize_hex_color(raw, "input.find_color.color")?;
            let tolerance =
                optional_integer(object, "tolerance", 0, 255)?.unwrap_or(DEFAULT_TOLERANCE);
            Ok(Some(FindColor { color, tolerance }))
        }
        Some(_) => Err(invalid(
            "input.find_color: expected a hex color string or {color,tolerance}",
        )),
    }
}
