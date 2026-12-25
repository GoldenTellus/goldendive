//! Fixed CDP JavaScript templates. MCP callers can never supply arbitrary JS;
//! every script is generated here from validated inputs, and no typed text,
//! cookies or field values are returned.

const CLICK_TEXT_TEMPLATE: &str = r#"(() => {
  const TARGET = __TARGET__;
  const needle = TARGET.trim().toLowerCase();
  if (!needle) return { ok: false, reason: "empty" };
  const visible = (el) => {
    if (!el || !(el instanceof Element)) return false;
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    return rect.width > 0 && rect.height > 0 && style.visibility !== "hidden" && style.display !== "none" && parseFloat(style.opacity || "1") > 0;
  };
  const labels = (el) => [
    el.innerText || el.textContent || "",
    el.getAttribute && el.getAttribute("aria-label") || "",
    el.getAttribute && el.getAttribute("content") || "",
    el.value || ""
  ].map((value) => String(value).trim().toLowerCase());
  const selector = 'a,button,[role="button"],[role="link"],input[type="submit"],input[type="button"],[onclick],[content],label,summary';
  const candidates = Array.from(document.querySelectorAll(selector)).filter((el) => {
    if (!visible(el)) return false;
    if (el.tagName === "INPUT" && String(el.type || "").toLowerCase() === "password") return false;
    return labels(el).some((value) => value.length > 0 && value.includes(needle));
  });
  const exact = candidates.find((el) => labels(el).some((value) => value === needle));
  const el = exact || candidates[0];
  if (!el) return { ok: false, reason: "not_found" };
  el.scrollIntoView({ block: "center", inline: "center" });
  el.click();
  return { ok: true, tag: String(el.tagName || "").toLowerCase() };
})()"#;

const TYPE_TEXT_TEMPLATE: &str = r#"(() => {
  const TEXT = __TEXT__;
  const active = document.activeElement;
  if (!active || active === document.body || active === document.documentElement) return { ok: false, reason: "no_focus" };
  const tag = String(active.tagName || "").toUpperCase();
  const type = String(active.getAttribute && active.getAttribute("type") || "").toLowerCase();
  const autocomplete = String(active.getAttribute && active.getAttribute("autocomplete") || "").toLowerCase();
  if (type === "password" || autocomplete.includes("password")) return { ok: false, reason: "secure_field" };
  const isContentEditable = active.isContentEditable === true;
  const isTextarea = tag === "TEXTAREA";
  const isTextInput = tag === "INPUT" && ["text", "search", "email", "url", "tel", "number"].includes(type || "text");
  if (!isContentEditable && !isTextarea && !isTextInput) return { ok: false, reason: "not_editable" };
  if (typeof active.value === "string" && active.maxLength > 0 && active.value.length + TEXT.length > active.maxLength) return { ok: false, reason: "too_long" };
  if (typeof active.value === "string" && active.value.length + TEXT.length > __MAX_VALUE__) return { ok: false, reason: "too_long" };
  active.focus();
  let inserted = false;
  const editableValue = typeof active.value === "string" && !isContentEditable;
  try { inserted = document.execCommand("insertText", false, TEXT); } catch (error) { inserted = false; }
  if (!inserted && editableValue) {
    active.value = active.value + TEXT;
    inserted = true;
  } else if (!inserted && isContentEditable) {
    active.textContent = (active.textContent || "") + TEXT;
    inserted = true;
  }
  active.dispatchEvent(new Event("input", { bubbles: true }));
  return { ok: inserted, reason: inserted ? undefined : "insert_failed", length: TEXT.length };
})()"#;

pub fn click_text_script(text: &str) -> String {
    CLICK_TEXT_TEMPLATE.replace("__TARGET__", &js_string(text))
}

pub fn type_text_script(text: &str, max_value_chars: usize) -> String {
    TYPE_TEXT_TEMPLATE
        .replace("__TEXT__", &js_string(text))
        .replace("__MAX_VALUE__", &max_value_chars.to_string())
}

fn js_string(value: &str) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "\"\"".to_string())
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}
