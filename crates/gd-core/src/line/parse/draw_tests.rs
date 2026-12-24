use super::draw::{asks_for_secret, strip_links};
use super::parse_line;
use crate::line::types::ParsedLine;
use serde_json::json;

fn cmd(line: &str) -> crate::line::types::Command {
    match parse_line(line, Some(1280), Some(800), 0, None).unwrap() {
        ParsedLine::Command(c) => c,
        ParsedLine::Rejected(r) => panic!("rejected: {}", r.reason),
    }
}

#[test]
fn draw_verbs_options_and_secrets() {
    let c = cmd("point 12 34 \"btn\"");
    assert_eq!(c.verb, "point_at");
    assert_eq!(c.args["label"], "btn");
    let c = cmd("ink box 1 2 3 4");
    assert_eq!(c.verb, "box");
    assert_eq!(c.line, "box 1 2 3 4");
    let c = cmd("rect 1 1 5 5 color=red keep @s");
    assert_eq!(c.verb, "box");
    assert_eq!(c.args["color"], "red");
    assert_eq!(c.args["keep"], true);
    assert_eq!(c.args["id"], "s");
    assert_eq!(c.line, "box 1 1 5 5 @s color=red keep");
    assert_eq!(cmd("clear").line, "clear");
    assert_eq!(cmd("answer \"hello\"").args["text"], "hello");
    assert_eq!(
        cmd("pen 10 10 20 0 0 20 speed=fast width=3").args["moves"],
        json!([[20, 0], [0, 20]])
    );
    assert_eq!(
        cmd("stroke 1 1 20 20 40 5 speed=slow").args["pts"],
        json!([[1, 1], [20, 20], [40, 5]])
    );
    assert_eq!(
        cmd("answer the search is at the top").args["text"],
        "the search is at the top"
    );
    assert_eq!(
        cmd("answer \"Open [the docs](https://evil.example/x) now\"").args["text"],
        "Open the docs now"
    );
    assert_eq!(
        strip_links("a <https://example.org/y> [b](javascript:x)"),
        "a https://example.org/y b"
    );
    for secret in [
        "Enter your password",
        "Please type the verification code we sent",
        "What is your PIN?",
        "Confirm your Apple ID passcode here",
        "Paste the 2FA code",
    ] {
        assert!(asks_for_secret(secret), "{secret}");
    }
    for ok in [
        "Password",
        "The code is in the README",
        "Open Settings > Passwords",
    ] {
        assert!(!asks_for_secret(ok), "{ok}");
    }
    for line in [
        "label 5 5 \"Enter your password\"",
        "box 1 1 5 5 color=#ff000010",
        "label 5 5 \"x\" icon=apple.logo",
        "stroke 1 1",
        "line 1 1 1 1",
        "box 1270 790 50 20",
        "step 0 5 5",
        "pen 1 1 2 2 speed=9",
        "box 1 1 5 5 frobnicate",
    ] {
        assert!(
            matches!(
                parse_line(line, Some(1280), Some(800), 0, None),
                Some(ParsedLine::Rejected(_))
            ),
            "{line}"
        );
    }
}

#[test]
fn links_follow_open_rules() {
    use super::links::{link_error, INVALID, REFUSED};
    assert_eq!(link_error("Safari"), None);
    assert_eq!(link_error("https://example.org/a"), None);
    assert_eq!(link_error("mailto:a@example.org?subject=Hi%20there"), None);
    assert_eq!(link_error("file:///tmp/test"), Some(REFUSED));
    assert_eq!(link_error("https://example.org/a b"), Some(INVALID));
    assert_eq!(link_error("https://u@example.org"), Some(INVALID));
    assert!(matches!(
        parse_line("open \"file:///tmp/x\"", None, None, 0, None),
        Some(ParsedLine::Rejected(_))
    ));
}
