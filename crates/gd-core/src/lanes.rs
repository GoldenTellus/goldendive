use crate::ir::Target;

/// Shared vs exclusive classification for same-app concurrency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepClass {
    Shared,
    Exclusive,
}

/// App lane key; `None` means a global exclusive barrier.
pub fn lane_key(app: Option<&str>) -> Option<String> {
    app.map(|a| a.trim().to_ascii_lowercase())
        .filter(|a| !a.is_empty())
}

/// Pointer-only steps and wait/vision locating may share an app lane; text/key/element work is exclusive.
pub fn classify_step(op: &str, target: Option<&Target>) -> StepClass {
    let op = op.trim();
    if op == "pointer.click" {
        return match target {
            Some(Target::Element { .. }) => StepClass::Exclusive,
            _ => StepClass::Shared,
        };
    }
    let shared = [
        "pointer.move",
        "pointer.drag",
        "pointer.path",
        "pointer.scroll",
        "wait",
        "vision.locate_click",
        "element.shift",
    ];
    if shared.contains(&op) {
        StepClass::Shared
    } else {
        StepClass::Exclusive
    }
}

/// Cross-process front-activity lock model.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Desk {
    holder: Option<String>,
}

impl Desk {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_held(&self) -> bool {
        self.holder.is_some()
    }
    pub fn holder(&self) -> Option<&str> {
        self.holder.as_deref()
    }
    /// Acquire for a front-requiring request; re-entrant for the same ticket.
    pub fn acquire(&mut self, ticket: &str) -> bool {
        match &self.holder {
            Some(current) if current != ticket => false,
            _ => {
                self.holder = Some(ticket.to_string());
                true
            }
        }
    }
    pub fn release(&mut self, ticket: &str) {
        if self.holder.as_deref() == Some(ticket) {
            self.holder = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{CoordSpace, Target};

    #[test]
    fn lane_key_normalizes_and_global_none() {
        assert_eq!(lane_key(Some("  Safari ")), Some("safari".into()));
        assert_eq!(lane_key(Some("  ")), None);
        assert_eq!(lane_key(None), None);
    }

    #[test]
    fn shared_pointer_vs_exclusive_input() {
        let point = Target::Point {
            x: 1.0,
            y: 2.0,
            space: CoordSpace::Px,
        };
        let element = Target::Element {
            snapshot_id: "c1".into(),
            index: 3,
        };
        assert_eq!(
            classify_step("pointer.click", Some(&point)),
            StepClass::Shared
        );
        assert_eq!(
            classify_step("pointer.click", Some(&element)),
            StepClass::Exclusive
        );
        assert_eq!(classify_step("pointer.drag", None), StepClass::Shared);
        assert_eq!(classify_step("type", None), StepClass::Exclusive);
        assert_eq!(classify_step("key.chord", None), StepClass::Exclusive);
        assert_eq!(classify_step("element.shift", None), StepClass::Shared);
    }

    #[test]
    fn desk_is_reentrant_and_exclusive_across_tickets() {
        let mut desk = Desk::new();
        assert!(desk.acquire("t1"));
        assert!(desk.acquire("t1"));
        assert!(!desk.acquire("t2"));
        desk.release("t2");
        assert!(desk.is_held());
        desk.release("t1");
        assert!(!desk.is_held());
        assert!(desk.acquire("t2"));
    }
}
