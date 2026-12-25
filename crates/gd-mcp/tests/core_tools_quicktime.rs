mod support;

use serde_json::{json, Value};
use support::core_tools::{
    assert_static_argv_safe, error_code_from_result, execute, executor, ok, FakeRunner, TempHome,
};

fn info_json(current: f64, playing: bool) -> String {
    json!({
        "ok": true,
        "name": "movie.mp4",
        "path": "/tmp/movie.mp4",
        "duration": 12.5,
        "current_time": current,
        "playing": playing
    })
    .to_string()
}

fn frames_result(times: &[f64], find_color: Value) -> Value {
    let frames: Vec<Value> = times
        .iter()
        .enumerate()
        .map(|(index, time)| json!({"index": index, "time": time, "sampled": true}))
        .collect();
    json!({
        "ok": true,
        "duration": 10.0,
        "frames": frames,
        "find_color": find_color
    })
}

#[test]
fn quicktime_info_and_seek_verify_readback() {
    let home = TempHome::new("quicktime-info");
    let runner = FakeRunner::new(vec![ok(&info_json(3.25, false))]);
    let exec = executor(&runner, &home.home);
    let info = execute(&exec, "core.quicktime", json!({"action": "info"})).unwrap();
    assert_eq!(info["action"], "info");
    assert_eq!(info["name"], "movie.mp4");
    assert_eq!(info["path"], "/tmp/movie.mp4");
    assert_eq!(info["duration"], 12.5);
    assert_eq!(info["readback"]["current_time"], 3.25);
    assert_eq!(info["readback"]["playing"], false);
    assert_eq!(info["readback"]["verified"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    assert_static_argv_safe(&calls);
    assert_eq!(calls[0].args[0], "-l");
    assert_eq!(calls[0].args[1], "JavaScript");

    let runner = FakeRunner::new(vec![
        ok(r#"{"ok":true,"name":"movie.mp4","current_time":42.0}"#),
        ok(&info_json(42.0, false)),
    ]);
    let exec = executor(&runner, &home.home);
    let sought = execute(
        &exec,
        "core.quicktime",
        json!({"action": "seek", "seconds": 42, "pause": true}),
    )
    .expect("seek");
    assert_eq!(sought["action"], "seek");
    assert_eq!(sought["seconds"], 42.0);
    assert_eq!(sought["pause"], true);
    assert_eq!(sought["readback"]["current_time"], 42.0);
    assert_eq!(sought["readback"]["playing"], false);
    assert_eq!(sought["readback"]["verified"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].args[5], "42");
    assert_eq!(calls[0].args[6], "true");
    assert!(!calls[0].args[3].contains("42"));
    assert_static_argv_safe(&calls);
}

#[test]
fn quicktime_seek_readback_errors_are_honest() {
    let home = TempHome::new("quicktime-seek-errors");
    let runner = FakeRunner::new(vec![
        ok(r#"{"ok":true,"name":"movie.mp4","current_time":10}"#),
        ok(&info_json(1.0, false)),
    ]);
    let exec = executor(&runner, &home.home);
    let mismatch = execute(
        &exec,
        "core.quicktime",
        json!({"action": "seek", "seconds": 10}),
    );
    assert_eq!(error_code_from_result(&mismatch), "readback_failed");

    let runner = FakeRunner::new(vec![
        ok(r#"{"ok":true,"name":"movie.mp4","current_time":10}"#),
        ok(&info_json(10.0, true)),
    ]);
    let exec = executor(&runner, &home.home);
    let still_playing = execute(
        &exec,
        "core.quicktime",
        json!({"action": "seek", "seconds": 10, "pause": true}),
    );
    assert_eq!(error_code_from_result(&still_playing), "readback_failed");

    let runner = FakeRunner::new(vec![ok(r#"{"ok":false,"error":"no_document"}"#)]);
    let exec = executor(&runner, &home.home);
    let no_doc = execute(
        &exec,
        "core.quicktime",
        json!({"action": "seek", "seconds": 1}),
    );
    assert_eq!(error_code_from_result(&no_doc), "not_found");
}

#[test]
fn quicktime_sample_frames_and_merged_find_color() {
    let home = TempHome::new("quicktime-frames");
    let response = frames_result(
        &[1.0, 2.0, 3.0, 4.0],
        json!({"matched": true, "frame_index": 2, "time": 3.0, "color": [255, 0, 0]}),
    );
    let runner = FakeRunner::new(vec![ok(&response.to_string())]);
    let exec = executor(&runner, &home.home);
    let sampled = execute(
        &exec,
        "core.quicktime",
        json!({
            "action": "sample_frames",
            "start": 1,
            "end": 4,
            "count": 4,
            "pause": true,
            "find_color": "#FF0000"
        }),
    )
    .expect("sample frames");
    assert_eq!(sampled["action"], "sample_frames");
    assert_eq!(sampled["count"], 4);
    assert_eq!(sampled["start"], 1.0);
    assert_eq!(sampled["end"], 4.0);
    assert_eq!(sampled["frames"].as_array().unwrap().len(), 4);
    assert_eq!(sampled["find_color"]["matched"], true);
    assert_eq!(sampled["readback"]["frames_returned"], 4);
    assert_eq!(sampled["readback"]["find_color_verified"], true);
    assert_eq!(sampled["readback"]["verified"], true);
    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].args[5..],
        [
            "1".to_string(),
            "4".to_string(),
            "4".to_string(),
            "true".to_string(),
            "#ff0000".to_string(),
            "40".to_string()
        ]
    );
    assert!(!calls[0].args[3].contains("#ff0000"));
    assert_static_argv_safe(&calls);

    // Default count is 16 and an omitted end uses the asset duration.
    let times: Vec<f64> = (0..16).map(|index| index as f64 * 10.0 / 15.0).collect();
    let response = frames_result(&times, json!({"matched": false}));
    let runner = FakeRunner::new(vec![ok(&response.to_string())]);
    let exec = executor(&runner, &home.home);
    let defaults = execute(
        &exec,
        "core.quicktime",
        json!({
            "action": "sample_frames",
            "find_color": {"color": "ff0000", "tolerance": 25}
        }),
    )
    .expect("default frames");
    assert_eq!(defaults["count"], 16);
    assert_eq!(defaults["end"], 10.0);
    assert_eq!(defaults["readback"]["frames_returned"], 16);
    let args = &runner.calls()[0].args;
    assert_eq!(args[5], "0");
    assert_eq!(args[6], "");
    assert_eq!(args[7], "16");
    assert_eq!(args[8], "false");
    assert_eq!(args[9], "#ff0000");
    assert_eq!(args[10], "25");

    let response = frames_result(&[1.0, 2.0, 3.0, 4.0], json!({"matched": false}));
    let runner = FakeRunner::new(vec![ok(&response.to_string())]);
    let exec = executor(&runner, &home.home);
    let no_match = execute(
        &exec,
        "core.quicktime",
        json!({
            "action": "sample_frames",
            "start": 1,
            "end": 4,
            "count": 4,
            "find_color": "#00ff00"
        }),
    )
    .expect("no color match is still a confirmed sample");
    assert_eq!(no_match["find_color"]["matched"], false);
    assert_eq!(no_match["readback"]["find_color_verified"], true);
}

#[test]
fn quicktime_sample_frames_readback_failures_and_validation() {
    let home = TempHome::new("quicktime-frames-errors");
    // Fewer frames than requested.
    let short = frames_result(&[1.0, 2.0, 3.0], json!({"matched": false}));
    let runner = FakeRunner::new(vec![ok(&short.to_string())]);
    let exec = executor(&runner, &home.home);
    let too_few = execute(
        &exec,
        "core.quicktime",
        json!({"action": "sample_frames", "start": 1, "end": 4, "count": 4}),
    );
    assert_eq!(error_code_from_result(&too_few), "readback_failed");

    // A frame that was not sampled fails readback.
    let mut unsampled = frames_result(&[1.0, 2.0, 3.0, 4.0], Value::Null);
    unsampled["frames"][1]["sampled"] = json!(false);
    let runner = FakeRunner::new(vec![ok(&unsampled.to_string())]);
    let exec = executor(&runner, &home.home);
    let failed = execute(
        &exec,
        "core.quicktime",
        json!({"action": "sample_frames", "start": 1, "end": 4, "count": 4}),
    );
    assert_eq!(error_code_from_result(&failed), "readback_failed");

    // Out-of-range frame time fails readback.
    let outside = frames_result(&[1.0, 2.0, 3.0, 9.0], Value::Null);
    let runner = FakeRunner::new(vec![ok(&outside.to_string())]);
    let exec = executor(&runner, &home.home);
    let out = execute(
        &exec,
        "core.quicktime",
        json!({"action": "sample_frames", "start": 1, "end": 4, "count": 4}),
    );
    assert_eq!(error_code_from_result(&out), "readback_failed");

    // Requested find_color without a find_color result fails readback.
    let no_color = frames_result(&[1.0, 2.0, 3.0, 4.0], Value::Null);
    let runner = FakeRunner::new(vec![ok(&no_color.to_string())]);
    let exec = executor(&runner, &home.home);
    let missing_color = execute(
        &exec,
        "core.quicktime",
        json!({
            "action": "sample_frames",
            "start": 1,
            "end": 4,
            "count": 4,
            "find_color": "#ff0000"
        }),
    );
    assert_eq!(error_code_from_result(&missing_color), "readback_failed");

    let runner = FakeRunner::new(vec![ok(r#"{"ok":false,"error":"no_document"}"#)]);
    let exec = executor(&runner, &home.home);
    let no_doc = execute(&exec, "core.quicktime", json!({"action": "sample_frames"}));
    assert_eq!(error_code_from_result(&no_doc), "not_found");

    let runner = FakeRunner::new(vec![]);
    let exec = executor(&runner, &home.home);
    for input in [
        json!({"action": "find_color", "color": "#ff0000"}),
        json!({"action": "sample_frames", "count": 3}),
        json!({"action": "sample_frames", "count": 26}),
        json!({"action": "sample_frames", "count": 4.5}),
        json!({"action": "sample_frames", "start": -1}),
        json!({"action": "sample_frames", "start": 5, "end": 5}),
        json!({"action": "sample_frames", "start": 6, "end": 5}),
        json!({"action": "sample_frames", "pause": "yes"}),
        json!({"action": "sample_frames", "find_color": "red"}),
        json!({"action": "sample_frames", "find_color": {"color": "#ff0000", "tolerance": 300}}),
        json!({"action": "sample_frames", "find_color": {"color": "#ff0000", "extra": 1}}),
        json!({"action": "seek"}),
        json!({"action": "seek", "seconds": -1}),
        json!({"action": "seek", "seconds": "10"}),
        json!({"action": "info", "extra": true}),
        json!({"action": "jump"}),
    ] {
        let result = execute(&exec, "core.quicktime", input);
        assert_eq!(error_code_from_result(&result), "invalid_args");
    }
    assert!(runner.calls().is_empty());
}
