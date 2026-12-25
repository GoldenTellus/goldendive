//! `core.files` `read_pdf`: PDFKit JXA extraction with mdls/textutil fallback.
use std::fs;
use std::io;

use serde_json::{json, Value};

use super::error::{
    backend_error, ensure_success, invalid, not_found, permission_denied, readback_failed,
};
use super::{result_value, CoreToolsExecutor};
use crate::registry::ToolError;

const ACTION_ID: &str = "core.files";
const MAX_PDF_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PDF_TEXT_CHARS: usize = 200_000;

const PDFKIT_SCRIPT: &str = r#"ObjC.import('PDFKit');
ObjC.import('Foundation');
function run(argv) {
  try {
    var url = $.NSURL.fileURLWithPath(argv[0]);
    var doc = $.PDFDocument.alloc.initWithURL(url);
    if (!doc) { return JSON.stringify({ok:false,error:'open_failed'}); }
    var pages = Number(doc.pageCount);
    if (!pages || pages < 1) { return JSON.stringify({ok:false,error:'readback_failed'}); }
    var chunks = [];
    var maxPages = Math.min(pages, 200);
    var budget = 200000;
    var used = 0;
    var truncated = pages > maxPages;
    for (var i = 0; i < maxPages; i++) {
      var text = '';
      try { text = ObjC.unwrap(doc.pageAtIndex(i).string) || ''; } catch (e) { text = ''; }
      if (used + text.length > budget) {
        text = text.substring(0, Math.max(0, budget - used));
        truncated = true;
      }
      used += text.length;
      chunks.push(text);
      if (truncated) { break; }
    }
    return JSON.stringify({ok:true, pages: pages, text: chunks.join('\n'), truncated: truncated});
  } catch (e) {
    return JSON.stringify({ok:false, error:'open_failed'});
  }
}"#;

struct Extracted {
    pages: Option<i64>,
    text: String,
    truncated: bool,
    method: &'static str,
}

pub(crate) fn read_pdf(exec: &CoreToolsExecutor, raw_path: &str) -> Result<Value, ToolError> {
    let resolved = exec.paths().resolve_existing(raw_path)?;
    let meta = fs::metadata(&resolved.path).map_err(|error| map_fs(error, "read_pdf"))?;
    if !meta.is_file() {
        return Err(invalid("input.path: expected a PDF file"));
    }
    if !resolved
        .path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        return Err(invalid("input.path: read_pdf requires a .pdf file"));
    }
    let size_bytes = meta.len();
    if size_bytes > MAX_PDF_BYTES {
        return Err(invalid(format!(
            "input.path: PDF exceeds {MAX_PDF_BYTES} bytes"
        )));
    }
    let path_string = resolved.path.to_string_lossy().into_owned();
    let primary = try_pdfkit(exec, &path_string);
    let extracted = match primary {
        Ok(Some(extracted)) => extracted,
        primary_result => {
            let fallback = try_fallback(exec, &path_string);
            match fallback {
                Ok(Some(extracted)) => extracted,
                Ok(None) => {
                    return Err(primary_result
                        .err()
                        .unwrap_or_else(|| readback_failed("PDF extraction failed")));
                }
                Err(fallback_err) => {
                    return Err(match primary_result.err() {
                        Some(primary_err) => prefer_error(primary_err, fallback_err),
                        None => fallback_err,
                    });
                }
            }
        }
    };
    let after = fs::metadata(&resolved.path).map_err(|error| map_fs(error, "read_pdf readback"))?;
    if !after.is_file() || after.len() != size_bytes {
        return Err(readback_failed(
            "read_pdf readback failed: file changed during extraction",
        ));
    }
    if extracted.pages.is_some_and(|pages| pages < 1) {
        return Err(readback_failed("read_pdf readback failed: no pages"));
    }
    let text_chars = extracted.text.chars().count();
    let pages_json = extracted.pages.map_or(Value::Null, Value::from);
    let mut value = result_value(
        ACTION_ID,
        "files",
        "read_pdf",
        format!(
            "read PDF ({} page(s), {} char(s), {})",
            extracted
                .pages
                .map_or_else(|| "unknown".to_string(), |pages| pages.to_string()),
            text_chars,
            extracted.method
        ),
        json!({
            "path_exists": true,
            "size_bytes": size_bytes,
            "pages": pages_json,
            "text_chars": text_chars,
            "truncated": extracted.truncated,
            "verified": true,
        }),
    );
    value["path"] = json!(raw_path);
    value["resolved_path"] = json!(path_string);
    value["pages"] = pages_json;
    value["text"] = json!(extracted.text);
    value["extraction"] = json!(extracted.method);
    value["size_bytes"] = json!(size_bytes);
    value["truncated"] = json!(extracted.truncated);
    Ok(value)
}

fn prefer_error(primary: ToolError, fallback: ToolError) -> ToolError {
    if primary.code == "permission_denied" || primary.code == "timeout" {
        primary
    } else if fallback.code == "permission_denied" || fallback.code == "timeout" {
        fallback
    } else if primary.code == "readback_failed" || fallback.code == "readback_failed" {
        readback_failed("PDF extraction failed: PDFKit and fallback unavailable")
    } else {
        primary
    }
}

fn try_pdfkit(exec: &CoreToolsExecutor, path: &str) -> Result<Option<Extracted>, ToolError> {
    let output = exec.run_jxa(
        PDFKIT_SCRIPT,
        &[path.to_string()],
        CoreToolsExecutor::long_timeout_ms(),
    )?;
    let stdout = match ensure_success(&output, "read_pdf PDFKit") {
        Ok(stdout) => stdout,
        Err(error) if error.code == "permission_denied" => return Err(error),
        Err(_) => return Ok(None),
    };
    let value: Value = match serde_json::from_str(stdout.trim()) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    if value.get("ok").and_then(Value::as_bool) != Some(true) {
        return Ok(None);
    }
    let pages = match value.get("pages").and_then(Value::as_i64) {
        Some(pages) if pages >= 1 => pages,
        _ => return Ok(None),
    };
    let mut text = value
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut truncated = value
        .get("truncated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if text.chars().count() > MAX_PDF_TEXT_CHARS {
        text = text.chars().take(MAX_PDF_TEXT_CHARS).collect();
        truncated = true;
    }
    Ok(Some(Extracted {
        pages: Some(pages),
        text,
        truncated,
        method: "pdfkit",
    }))
}

fn try_fallback(exec: &CoreToolsExecutor, path: &str) -> Result<Option<Extracted>, ToolError> {
    let mut pages = None;
    let mut text = None;
    let mut errors = Vec::new();
    let mdls_args = vec![
        "-raw".to_string(),
        "-name".to_string(),
        "kMDItemNumberOfPages".to_string(),
        path.to_string(),
    ];
    match exec.run_command(
        "/usr/bin/mdls",
        &mdls_args,
        CoreToolsExecutor::default_timeout_ms(),
    ) {
        Ok(output) if output.status == 0 => {
            if let Ok(count) = output.stdout.trim().parse::<i64>() {
                if count >= 1 {
                    pages = Some(count);
                }
            }
        }
        Ok(output) => {
            if let Err(error) = ensure_success(&output, "read_pdf mdls") {
                errors.push(error);
            }
        }
        Err(error) => errors.push(error),
    }
    let textutil_args = vec![
        "-convert".to_string(),
        "txt".to_string(),
        "-stdout".to_string(),
        path.to_string(),
    ];
    match exec.run_command(
        "/usr/bin/textutil",
        &textutil_args,
        CoreToolsExecutor::long_timeout_ms(),
    ) {
        Ok(output) if output.status == 0 => text = Some(output.stdout.clone()),
        Ok(output) => {
            if let Err(error) = ensure_success(&output, "read_pdf textutil") {
                errors.push(error);
            }
        }
        Err(error) => errors.push(error),
    }
    let has_text = text.as_deref().is_some_and(|text| !text.is_empty());
    if pages.is_none() && !has_text {
        return match errors.into_iter().next() {
            Some(error) => Err(error),
            None => Ok(None),
        };
    }
    let mut text = text.unwrap_or_default();
    let mut truncated = false;
    if text.chars().count() > MAX_PDF_TEXT_CHARS {
        text = text.chars().take(MAX_PDF_TEXT_CHARS).collect();
        truncated = true;
    }
    Ok(Some(Extracted {
        pages,
        text,
        truncated,
        method: "mdls_textutil",
    }))
}

fn map_fs(error: io::Error, context: &str) -> ToolError {
    match error.kind() {
        io::ErrorKind::NotFound => not_found(format!("{context}: path not found")),
        io::ErrorKind::PermissionDenied => {
            permission_denied(format!("{context}: permission denied"))
        }
        _ => backend_error(format!("{context}: {error}")),
    }
}
