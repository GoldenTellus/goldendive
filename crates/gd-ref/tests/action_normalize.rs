mod support;
use serde_json::json;
use support::Fake;

#[test]
fn action_normalize_supports_step_helper_and_error_modes() {
    let mut fake = Fake::start();
    let step = fake.call(
        "action.normalize",
        json!({"step": {"quit": true}, "note": "still running"}),
    );
    assert_eq!(step["effect"], "partial");
    assert_eq!(step["route"], "quit");
    assert_eq!(step["source"], "gd-core-action-result");

    let wait = fake.call(
        "action.normalize",
        json!({"step": {"wait": 10}, "note": "settled", "lastAction": {"effect": "partial", "route": "ax"}}),
    );
    assert_eq!(wait["effect"], "confirmed");
    assert_eq!(wait["route"], "wait");

    let helper = fake.call(
        "action.normalize",
        json!({"op": "key", "reply": {"focusTaken": true}}),
    );
    assert_eq!(helper["effect"], "unverifiable");
    assert_eq!(helper["route"], "brief-focus");
    assert!(helper["hint"].as_str().unwrap().contains("no readback"));

    let err = fake.call("action.normalize", json!({"error": "needs-focus: x"}));
    assert_eq!(err["effect"], "refused");
    assert!(err["hint"].as_str().unwrap().contains("foreground focus"));

    let bad = fake.fail("action.normalize", json!({}));
    assert_eq!(bad["code"], "bad_request");
    let bad_step = fake.fail("action.normalize", json!({"step": "nope"}));
    assert_eq!(bad_step["code"], "bad_request");
    let bad_last = fake.fail(
        "action.normalize",
        json!({"step": {}, "lastAction": {"effect": "bogus"}}),
    );
    assert_eq!(bad_last["code"], "bad_request");
    fake.stop();
}
