use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstantRule {
    pub trigger: &'static str,
    pub command: &'static str,
}

pub fn builtin_rules() -> Vec<InstantRule> {
    vec![
        InstantRule {
            trigger: "go back",
            command: "press cmd+[",
        },
        InstantRule {
            trigger: "back",
            command: "press cmd+[",
        },
        InstantRule {
            trigger: "go forward",
            command: "press cmd+]",
        },
        InstantRule {
            trigger: "reload",
            command: "press cmd+r",
        },
        InstantRule {
            trigger: "new tab",
            command: "press cmd+t",
        },
        InstantRule {
            trigger: "next tab",
            command: "press ctrl+tab",
        },
        InstantRule {
            trigger: "previous tab",
            command: "press ctrl+shift+tab",
        },
        InstantRule {
            trigger: "zoom in",
            command: "press cmd+=",
        },
        InstantRule {
            trigger: "zoom out",
            command: "press cmd+-",
        },
        InstantRule {
            trigger: "scroll down",
            command: "scroll down",
        },
        InstantRule {
            trigger: "scroll up",
            command: "scroll up",
        },
        InstantRule {
            trigger: "find",
            command: "press cmd+f",
        },
        InstantRule {
            trigger: "undo",
            command: "press cmd+z",
        },
        InstantRule {
            trigger: "返回",
            command: "press cmd+[",
        },
        InstantRule {
            trigger: "前进",
            command: "press cmd+]",
        },
        InstantRule {
            trigger: "刷新",
            command: "press cmd+r",
        },
        InstantRule {
            trigger: "新建标签页",
            command: "press cmd+t",
        },
        InstantRule {
            trigger: "放大",
            command: "press cmd+=",
        },
        InstantRule {
            trigger: "缩小",
            command: "press cmd+-",
        },
        InstantRule {
            trigger: "向下滚动",
            command: "scroll down",
        },
        InstantRule {
            trigger: "向上滚动",
            command: "scroll up",
        },
        InstantRule {
            trigger: "查找",
            command: "press cmd+f",
        },
        InstantRule {
            trigger: "撤销",
            command: "press cmd+z",
        },
    ]
}

fn normalize(text: &str) -> String {
    text.trim()
        .trim_matches(|c: char| matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | ',' | '，'))
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn match_instant(text: &str) -> Option<&'static str> {
    let n = normalize(text);
    builtin_rules()
        .into_iter()
        .find(|r| r.trigger == n)
        .map(|r| r.command)
}

/// Suppresses the same instant command repeated within a short window (15s default).
#[derive(Debug, Clone)]
pub struct InstantMatcher {
    window_ms: u64,
    last: HashMap<&'static str, u64>,
}

impl Default for InstantMatcher {
    fn default() -> Self {
        Self::new(15_000)
    }
}

impl InstantMatcher {
    pub fn new(window_ms: u64) -> Self {
        Self {
            window_ms,
            last: HashMap::new(),
        }
    }
    pub fn match_text(&mut self, text: &str, now_ms: u64) -> Option<&'static str> {
        let command = match_instant(text)?;
        if let Some(prev) = self.last.get(command) {
            if now_ms.saturating_sub(*prev) < self.window_ms {
                return None;
            }
        }
        self.last.insert(command, now_ms);
        Some(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_english_and_chinese_shortcuts() {
        assert_eq!(match_instant("Go back."), Some("press cmd+["));
        assert_eq!(match_instant("  scroll   down "), Some("scroll down"));
        assert_eq!(match_instant("刷新"), Some("press cmd+r"));
        assert_eq!(match_instant("what is this"), None);
    }
    #[test]
    fn repeat_window_suppresses_duplicate_commands() {
        let mut m = InstantMatcher::default();
        assert_eq!(m.match_text("reload", 1_000), Some("press cmd+r"));
        assert_eq!(m.match_text("reload", 10_000), None);
        assert_eq!(m.match_text("reload", 16_000), Some("press cmd+r"));
    }
}
