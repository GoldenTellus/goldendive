use gd_core::{ActionEffect, Receipt};

/// Closing shortcut is allowed only for a readable native tool with a done message,
/// all steps ok, and a confirmed readback receipt (scope F-02).
pub fn can_close(
    readable_tool: bool,
    all_ok: bool,
    has_done_message: bool,
    receipt: Option<&Receipt>,
) -> bool {
    readable_tool
        && all_ok
        && has_done_message
        && receipt.is_some_and(|r| r.effect == ActionEffect::Confirmed)
}

#[derive(Debug, Clone, Default)]
pub struct ClosingGuard {
    readback_ok: bool,
}

impl ClosingGuard {
    pub fn new(readback_ok: bool) -> Self {
        Self { readback_ok }
    }
    pub fn may_finish_early(
        &self,
        all_ok: bool,
        has_done_message: bool,
        receipt: Option<&Receipt>,
    ) -> bool {
        can_close(self.readback_ok, all_ok, has_done_message, receipt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt(effect: ActionEffect) -> Receipt {
        Receipt::confirmed("p", "s").with_effect(effect)
    }

    #[test]
    fn only_confirmed_readback_can_close_early() {
        let r = receipt(ActionEffect::Confirmed);
        assert!(can_close(true, true, true, Some(&r)));
        assert!(!can_close(false, true, true, Some(&r)));
        assert!(!can_close(true, false, true, Some(&r)));
        assert!(!can_close(true, true, false, Some(&r)));
        assert!(!can_close(
            true,
            true,
            true,
            Some(&receipt(ActionEffect::Unverifiable))
        ));
        assert!(!can_close(true, true, true, None));
        assert!(ClosingGuard::new(true).may_finish_early(true, true, Some(&r)));
    }
}
