/// Confirmation request/reply contract (scope B-03).
#[derive(Debug, Clone, PartialEq)]
pub struct ConfirmRequest {
    pub confirm_id: String,
    pub cmd_id: Option<String>,
    pub summary: String,
    pub countdown_s: f64,
    pub manual_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmDecision {
    Approved,
    Denied,
    TimedOut,
    Withdrawn,
}

pub trait Approval: Send + Sync {
    fn confirm(&self, request: &ConfirmRequest) -> ConfirmDecision;
}

/// Default policy: deny everything (e.g., a client without UI or with no answer).
#[derive(Debug, Default, Clone, Copy)]
pub struct DenyAllApproval;

impl Approval for DenyAllApproval {
    fn confirm(&self, _request: &ConfirmRequest) -> ConfirmDecision {
        ConfirmDecision::Denied
    }
}

/// Resolve a reply and the timeout flag; timeout always wins, and absent reply denies.
pub fn resolve(reply: Option<bool>, timed_out: bool) -> ConfirmDecision {
    if timed_out {
        ConfirmDecision::TimedOut
    } else {
        match reply {
            Some(true) => ConfirmDecision::Approved,
            Some(false) | None => ConfirmDecision::Denied,
        }
    }
}

/// Withdraw a request that was never sent; never treated as approved.
pub fn withdraw() -> ConfirmDecision {
    ConfirmDecision::Withdrawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_is_denial_and_absent_reply_denies() {
        assert_eq!(resolve(Some(true), true), ConfirmDecision::TimedOut);
        assert_eq!(resolve(Some(false), false), ConfirmDecision::Denied);
        assert_eq!(resolve(None, false), ConfirmDecision::Denied);
        assert_eq!(resolve(Some(true), false), ConfirmDecision::Approved);
        assert_eq!(withdraw(), ConfirmDecision::Withdrawn);
    }

    #[test]
    fn deny_all_default() {
        let req = ConfirmRequest {
            confirm_id: "c1".into(),
            cmd_id: Some("1".into()),
            summary: "press return".into(),
            countdown_s: 60.0,
            manual_only: false,
        };
        assert_eq!(DenyAllApproval.confirm(&req), ConfirmDecision::Denied);
    }
}
