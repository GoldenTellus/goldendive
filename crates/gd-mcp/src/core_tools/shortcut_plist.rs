//! Minimal unsigned Shortcuts workflow plist builder for `core.shortcuts create`.
#[derive(Debug, Clone)]
pub(crate) struct ShortcutAction {
    pub kind: String,
    pub text: Option<String>,
    pub url: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
    pub body: Option<String>,
}

pub(crate) fn build_unsigned_xml(name: &str, actions: &[ShortcutAction]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n",
    );
    out.push_str(&format!(
        "  <key>WFWorkflowName</key><string>{}</string>\n",
        escape(name)
    ));
    out.push_str("  <key>WFWorkflowActions</key>\n  <array>\n");
    for action in actions {
        let (identifier, params) = action_spec(action);
        out.push_str("    <dict>\n");
        out.push_str(&format!(
            "      <key>WFWorkflowActionIdentifier</key><string>{}</string>\n",
            escape(identifier)
        ));
        out.push_str("      <key>WFWorkflowActionParameters</key>\n      <dict>\n");
        for (key, value) in params {
            out.push_str(&format!(
                "        <key>{}</key><string>{}</string>\n",
                escape(key),
                escape(&value)
            ));
        }
        out.push_str("      </dict>\n    </dict>\n");
    }
    out.push_str(
        "  </array>\n\
         \x20 <key>WFWorkflowClientVersion</key><string>900</string>\n\
         \x20 <key>WFWorkflowMinimumClientVersion</key><integer>900</integer>\n\
         \x20 <key>WFWorkflowIcon</key>\n\
         \x20 <dict>\n\
         \x20   <key>WFWorkflowIconStartColor</key><integer>4282601983</integer>\n\
         \x20   <key>WFWorkflowIconGlyphNumber</key><integer>59511</integer>\n\
         \x20 </dict>\n\
         \x20 <key>WFWorkflowImportQuestions</key><array/>\n\
         \x20 <key>WFWorkflowTypes</key><array/>\n\
         </dict>\n</plist>\n",
    );
    out
}

fn action_spec(action: &ShortcutAction) -> (&'static str, Vec<(&'static str, String)>) {
    let first = |options: &[&Option<String>]| -> String {
        options
            .iter()
            .find_map(|option| option.as_deref())
            .unwrap_or_default()
            .to_string()
    };
    match action.kind.as_str() {
        "show_result" => (
            "is.workflow.actions.showresult",
            vec![(
                "Text",
                first(&[&action.text, &action.body, &action.message]),
            )],
        ),
        "show_alert" => (
            "is.workflow.actions.alert",
            vec![
                ("AlertTitle", first(&[&action.title, &action.text])),
                (
                    "AlertMessage",
                    first(&[&action.message, &action.body, &action.text]),
                ),
            ],
        ),
        "show_notification" => (
            "is.workflow.actions.notification",
            vec![
                ("Title", first(&[&action.title, &action.text])),
                (
                    "Body",
                    first(&[&action.body, &action.message, &action.text]),
                ),
            ],
        ),
        "speak_text" => (
            "is.workflow.actions.speaktext",
            vec![(
                "WFText",
                first(&[&action.text, &action.message, &action.body]),
            )],
        ),
        "open_url" => (
            "is.workflow.actions.openurl",
            vec![("WFURL", first(&[&action.url]))],
        ),
        _ => (
            "is.workflow.actions.gettext",
            vec![(
                "WFTextActionText",
                first(&[&action.text, &action.message, &action.body]),
            )],
        ),
    }
}

fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}
