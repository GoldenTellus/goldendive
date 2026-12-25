//! `core.pages` / `core.textedit` `write_document` with guarded save paths.
use std::fs;
use std::io;

use serde_json::{json, Value};

use super::args::{action_arg, check_keys, optional_str, require_object, required_text};
use super::error::{
    backend_error, invalid, not_found, parse_json_output, permission_denied, readback_failed,
};
use super::paths::MAX_PATH_CHARS;
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const MAX_DOCUMENT_CHARS: usize = 100_000;
const MAX_DOCUMENT_BYTES: usize = 128 * 1024;

const TEXTEDIT_WRITE: &str = r#"ObjC.import('Foundation');
function run(argv) {
  try {
    var app = Application('TextEdit');
    var doc = app.make({new: 'document'});
    doc.text = argv[0];
    if (argv[1]) { doc.save({in: $.NSURL.fileURLWithPath(argv[1])}); }
    return JSON.stringify({ok:true, name: String(doc.name()), saved: !!argv[1]});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

const TEXTEDIT_READ: &str = r#"function run(argv) {
  try {
    var app = Application('TextEdit');
    if (!app.documents || app.documents.length === 0) { return JSON.stringify({ok:false,error:'no_document'}); }
    var doc = app.documents[0];
    return JSON.stringify({ok:true, name: String(doc.name()), text: String(doc.text())});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

const PAGES_WRITE: &str = r#"ObjC.import('Foundation');
function run(argv) {
  try {
    var app = Application('Pages');
    var doc = app.make({new: 'document'});
    doc.bodyText = argv[0];
    if (argv[1]) { doc.save({in: $.NSURL.fileURLWithPath(argv[1])}); }
    return JSON.stringify({ok:true, name: String(doc.name()), saved: !!argv[1]});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

const PAGES_READ: &str = r#"function run(argv) {
  try {
    var app = Application('Pages');
    if (!app.documents || app.documents.length === 0) { return JSON.stringify({ok:false,error:'no_document'}); }
    var doc = app.documents[0];
    return JSON.stringify({ok:true, name: String(doc.name()), text: String(doc.bodyText())});
  } catch (e) { return JSON.stringify({ok:false, error:String(e)}); }
}"#;

#[derive(Clone, Copy)]
pub(crate) enum DocumentApp {
    Pages,
    TextEdit,
}

impl DocumentApp {
    fn tool(self) -> &'static str {
        match self {
            Self::Pages => "pages",
            Self::TextEdit => "textedit",
        }
    }

    fn write_script(self) -> &'static str {
        match self {
            Self::Pages => PAGES_WRITE,
            Self::TextEdit => TEXTEDIT_WRITE,
        }
    }

    fn read_script(self) -> &'static str {
        match self {
            Self::Pages => PAGES_READ,
            Self::TextEdit => TEXTEDIT_READ,
        }
    }
}

pub(crate) fn execute(
    exec: &CoreToolsExecutor,
    input: &Value,
    app: DocumentApp,
) -> Result<Value, ToolError> {
    let input = require_object(input)?;
    action_arg(input, &["write_document"], None)?;
    check_keys(input, &["action", "text", "save_path", "open_with"])?;
    let text = required_text(input, "text", MAX_DOCUMENT_CHARS)?;
    if text.len() > MAX_DOCUMENT_BYTES {
        return Err(invalid(format!(
            "input.text: exceeds {MAX_DOCUMENT_BYTES} bytes"
        )));
    }
    let save_path = optional_str(input, "save_path", MAX_PATH_CHARS)?;
    let open_with = parse_open_with(input)?;
    let destination = match save_path {
        Some(raw) => {
            let path = exec.paths().resolve_destination(raw, None)?;
            if let Ok(meta) = fs::symlink_metadata(&path) {
                if meta.is_dir() {
                    return Err(invalid(
                        "input.save_path: expected a file path, not a directory",
                    ));
                }
            }
            Some(path)
        }
        None => None,
    };
    let destination_string = destination
        .as_ref()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    let argv = vec![text.to_string(), destination_string];
    let output = exec.run_jxa(
        app.write_script(),
        &argv,
        CoreToolsExecutor::long_timeout_ms(),
    )?;
    let written = parse_json_output(&output, "write_document")?;
    let name = written
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let chars = text.chars().count();
    let mut value = result_value(
        if app.tool() == "pages" {
            "core.pages"
        } else {
            "core.textedit"
        },
        app.tool(),
        "write_document",
        if destination.is_some() {
            format!("wrote {chars} char(s) and verified the saved file")
        } else {
            format!("wrote {chars} char(s) to a new document (readback confirmed)")
        },
        json!({}),
    );
    if let Some(path) = &destination {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(readback_failed(
                    "write_document readback found no saved document",
                ));
            }
            Err(error) => return Err(map_fs(error, "write_document")),
        };
        let non_empty = if meta.is_dir() {
            fs::read_dir(path)
                .map_err(|error| map_fs(error, "write_document"))?
                .next()
                .is_some()
        } else {
            meta.is_file() && meta.len() > 0
        };
        if !non_empty {
            return Err(readback_failed(
                "write_document readback found no saved document",
            ));
        }
        value["readback"] = json!({
            "saved_file": true,
            "path_exists": true,
            "is_dir": meta.is_dir(),
            "size_bytes": meta.len(),
            "verified": true,
        });
        value["save_path"] = json!(save_path);
        value["resolved_save_path"] = json!(path.to_string_lossy());
        value["saved"] = json!(true);
    } else {
        let readback_output = exec.run_jxa(
            app.read_script(),
            &[],
            CoreToolsExecutor::default_timeout_ms(),
        )?;
        let readback = parse_json_output(&readback_output, "write_document readback")?;
        let readback_text = readback
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !text_matches(text, readback_text) {
            return Err(readback_failed(
                "write_document readback text does not match the written text",
            ));
        }
        let readback_name = readback
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&name)
            .to_string();
        value["readback"] = json!({
            "text_matches": true,
            "chars": chars,
            "verified": true,
        });
        value["saved"] = json!(false);
        value["name"] = json!(readback_name);
    }
    value["name"] = value.get("name").cloned().unwrap_or_else(|| json!(name));
    value["chars"] = json!(chars);
    value["open_with"] = json!(open_with);
    Ok(value)
}

fn parse_open_with(input: &serde_json::Map<String, Value>) -> Result<Option<Value>, ToolError> {
    match input.get("open_with") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(flag)) => Ok(Some(Value::Bool(*flag))),
        Some(Value::String(text)) => {
            if text.trim().is_empty()
                || text.chars().count() > 64
                || text.chars().any(char::is_control)
            {
                return Err(invalid(
                    "input.open_with: expected at most 64 plain characters",
                ));
            }
            Ok(Some(Value::String(text.clone())))
        }
        Some(_) => Err(invalid("input.open_with: expected a string or boolean")),
    }
}

fn text_matches(expected: &str, actual: &str) -> bool {
    expected == actual
        || expected.trim_end_matches(['\n', '\r']) == actual.trim_end_matches(['\n', '\r'])
}

fn map_fs(error: io::Error, context: &str) -> ToolError {
    match error.kind() {
        io::ErrorKind::NotFound => not_found(format!("{context}: saved file not found")),
        io::ErrorKind::PermissionDenied => {
            permission_denied(format!("{context}: permission denied"))
        }
        _ => backend_error(format!("{context}: {error}")),
    }
}
