//! Return-in-field rules (`return_may_send` and editor/document exemptions).

use super::text::contains_word;
use crate::types::GateContext;

const DOCUMENT_APPS: [&str; 6] = [
    "com.apple.notes",
    "com.apple.textedit",
    "com.apple.iwork.pages",
    "com.microsoft.word",
    "md.obsidian",
    "net.shinyfrog.bear",
];
const CODE_EDITOR_APPS: [&str; 18] = [
    "com.apple.dt.xcode",
    "com.microsoft.vscode",
    "com.todesktop.230313mzl4w4u92",
    "com.jetbrains.intellij",
    "com.jetbrains.intellij.ce",
    "com.jetbrains.pycharm",
    "com.jetbrains.pycharm.ce",
    "com.jetbrains.webstorm",
    "com.jetbrains.goland",
    "com.jetbrains.clion",
    "com.jetbrains.rider",
    "com.jetbrains.rubymine",
    "com.jetbrains.phpstorm",
    "com.jetbrains.datagrip",
    "com.jetbrains.rustrover",
    "com.sublimetext.3",
    "com.sublimetext.4",
    "com.jetbrains.fleet",
];
const CHAT_WORDS: [&str; 16] = [
    "chat",
    "message",
    "reply",
    "comment",
    "ask",
    "prompt",
    "agent",
    "composer",
    "copilot",
    "assistant",
    "send",
    "question",
    "post",
    "write",
    "input",
    "compose",
];
const TERMINAL_WORDS: [&str; 12] = [
    "terminal",
    "console",
    "shell",
    "bash",
    "zsh",
    "fish",
    "powershell",
    "pwsh",
    "cmd",
    "ssh",
    "tty",
    "iterm",
];
const ADDRESS_BAR_NAMES: [&str; 2] = ["address and search bar", "search or enter address"];

fn label_heuristic(ctx: &GateContext) -> bool {
    let label = format!(
        "{} {}",
        ctx.field.label,
        ctx.target_label.clone().unwrap_or_default()
    )
    .to_ascii_lowercase();
    label.contains("send")
        || label.contains("message")
        || label.contains("发送")
        || label.contains("消息")
}

fn has_any_word(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| contains_word(text, w))
}

fn editor_exempt(ctx: &GateContext, role: &str, label: &str) -> bool {
    if !matches!(role, "axtextarea" | "document") {
        return false;
    }
    let app = ctx.app.as_deref().unwrap_or("").to_lowercase();
    let mut around = vec![label.to_string()];
    if let Some(target) = &ctx.target_label {
        around.push(target.to_lowercase().replace('_', " "));
    }
    if let Some(dialog) = &ctx.dialog_text {
        around.push(dialog.to_lowercase().replace('_', " "));
    }
    around.push(role.replace('_', " "));
    if around
        .iter()
        .any(|n| has_any_word(n, &CHAT_WORDS) || has_any_word(n, &TERMINAL_WORDS))
    {
        return false;
    }
    if CODE_EDITOR_APPS.contains(&app.as_str()) {
        let low = label.to_lowercase();
        return ["source editor", "editor content", "editor for"]
            .iter()
            .any(|p| {
                low.starts_with(p)
                    && low[p.len()..]
                        .chars()
                        .next()
                        .is_none_or(|c| !c.is_alphanumeric() && c != '_')
            });
    }
    DOCUMENT_APPS.contains(&app.as_str())
}

/// A text input whose Return can send or submit (upstream `return_may_send`).
pub fn return_may_send(ctx: &GateContext) -> bool {
    if label_heuristic(ctx) {
        return true;
    }
    let role = ctx.field.role.trim().to_ascii_lowercase();
    let label = ctx.field.label.trim();
    let text_input = matches!(
        role.as_str(),
        "axtextfield"
            | "axtextarea"
            | "axsearchfield"
            | "axcombobox"
            | "field"
            | "combobox"
            | "document"
    );
    if !text_input {
        return false;
    }
    if role == "axsearchfield" {
        return false;
    }
    let single_line = matches!(
        role.as_str(),
        "axtextfield" | "axsearchfield" | "axcombobox" | "field" | "combobox"
    );
    if single_line && ADDRESS_BAR_NAMES.contains(&label.to_ascii_lowercase().as_str()) {
        return false;
    }
    !editor_exempt(ctx, &role, label)
}
