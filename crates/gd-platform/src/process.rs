/// Process identity used to avoid PID-reuse / wrong-instance targeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub start_time: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInstance {
    pub app: String,
    pub identity: ProcessIdentity,
}

pub fn match_instance<'a>(
    instances: &'a [AppInstance],
    identity: &ProcessIdentity,
) -> Option<&'a AppInstance> {
    instances.iter().find(|i| &i.identity == identity)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_pid_and_start_time() {
        let a = AppInstance {
            app: "TextEdit".into(),
            identity: ProcessIdentity {
                pid: 42,
                start_time: 100,
            },
        };
        let b = AppInstance {
            app: "Safari".into(),
            identity: ProcessIdentity {
                pid: 43,
                start_time: 200,
            },
        };
        let list = vec![a.clone(), b];
        assert_eq!(
            match_instance(
                &list,
                &ProcessIdentity {
                    pid: 42,
                    start_time: 100
                }
            ),
            Some(&a)
        );
        assert_eq!(
            match_instance(
                &list,
                &ProcessIdentity {
                    pid: 42,
                    start_time: 999
                }
            ),
            None
        );
    }
}
