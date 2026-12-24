use crate::wire::WireCommand;

fn is_click_xy(line: &str) -> bool {
    let mut parts = line.split_whitespace();
    matches!(parts.next(), Some("click"))
        && matches!(parts.next(), Some(x) if !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
        && matches!(parts.next(), Some(y) if !y.is_empty() && y.bytes().all(|b| b.is_ascii_digit()))
        && parts.next().is_none()
}

fn is_single_window_line(line: &str) -> bool {
    matches!(
        line,
        "press left" | "press right" | "press up" | "press down"
    )
}

fn forbidden_private_fields(cmd: &WireCommand) -> Vec<&'static str> {
    let mut out = Vec::new();
    if cmd.target.is_some() {
        out.push("target");
    }
    if cmd.element.is_some() {
        out.push("element");
    }
    if cmd.image.is_some() {
        out.push("image");
    }
    if cmd.open_folder.is_some() {
        out.push("open_folder");
    }
    if cmd.after_click.is_some() {
        out.push("after_click");
    }
    if cmd.ax_only.is_some() {
        out.push("ax_only");
    }
    if cmd.frame_ts.is_some() {
        out.push("frame_ts");
    }
    if cmd.epoch.is_some() {
        out.push("epoch");
    }
    if cmd.elapsed_credit_ms.is_some() {
        out.push("elapsed_credit_ms");
    }
    if cmd.readonly_mode.is_some() {
        out.push("readonly_mode");
    }
    out
}

/// Validate the frozen schema's conditional WireCommand rules (private click / single window).
pub fn validate_wire_command(cmd: &WireCommand) -> Result<(), String> {
    if let Some(seq) = cmd.private_click_seq {
        if seq == 0 {
            return Err("private_click_seq must be >= 1".into());
        }
        if cmd.seq.is_none() || cmd.frame_seq.is_none() {
            return Err("private_click_seq requires seq and frame_seq".into());
        }
        if cmd.mode.as_deref() != Some("background") {
            return Err("private_click_seq requires mode=background".into());
        }
        if !is_click_xy(&cmd.line) {
            return Err("private_click_seq requires line `click X Y`".into());
        }
        let mut bad = forbidden_private_fields(cmd);
        if cmd.single_window.is_some() {
            bad.push("single_window");
        }
        if !bad.is_empty() {
            return Err(format!(
                "private_click_seq forbids fields: {}",
                bad.join(", ")
            ));
        }
    }
    if let Some(single) = cmd.single_window {
        if !single {
            return Err("single_window must be true when present".into());
        }
        if cmd.mode.as_deref() != Some("background") || cmd.frame_seq.is_none() {
            return Err("single_window requires mode=background and frame_seq".into());
        }
        if !is_single_window_line(&cmd.line) {
            return Err("single_window requires an arrow `press` line".into());
        }
        let mut bad = forbidden_private_fields(cmd);
        if cmd.private_click_seq.is_some() {
            bad.push("private_click_seq");
        }
        if !bad.is_empty() {
            return Err(format!("single_window forbids fields: {}", bad.join(", ")));
        }
    }
    Ok(())
}
