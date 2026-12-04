//! Bounded retry with backoff for transient errors (spec 003 §4: sharing
//! violations are retried for up to 10 seconds, then the step fails).

use super::{Clock, SysResult};
use std::time::Duration;

/// How long to keep trying. The numbers are starting values, tuned from
/// measurements later (spec 003 §13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Total time spent waiting before giving up.
    pub budget: Duration,
    pub first_delay: Duration,
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            budget: Duration::from_secs(10),
            first_delay: Duration::from_millis(50),
            max_delay: Duration::from_secs(1),
        }
    }
}

/// Runs `op`, retrying while it fails with a transient error and the waits so
/// far plus the next one fit in the budget. The waits are counted, not read
/// from the clock, so the fake clock gives the same result every run.
pub fn with_retry<T>(
    clock: &dyn Clock,
    policy: &RetryPolicy,
    mut op: impl FnMut() -> SysResult<T>,
) -> SysResult<T> {
    let mut waited = Duration::ZERO;
    let mut delay = policy.first_delay;
    loop {
        match op() {
            Err(e) if e.is_transient() && waited + delay <= policy.budget => {
                clock.sleep(delay);
                waited += delay;
                delay = (delay * 2).min(policy.max_delay);
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::SysError;
    use crate::sys::fake::FakeSystem;

    #[test]
    fn retries_until_success() {
        let sys = FakeSystem::new();
        let mut failures = 3;
        let r = with_retry(&sys, &RetryPolicy::default(), || {
            if failures > 0 {
                failures -= 1;
                Err(SysError::SharingViolation)
            } else {
                Ok(7)
            }
        });
        assert_eq!(r, Ok(7));
        assert_eq!(sys.slept(), Duration::from_millis(50 + 100 + 200));
    }

    #[test]
    fn gives_up_after_budget() {
        let sys = FakeSystem::new();
        let policy = RetryPolicy::default();
        let r: SysResult<()> = with_retry(&sys, &policy, || Err(SysError::SharingViolation));
        assert_eq!(r, Err(SysError::SharingViolation));
        assert!(sys.slept() <= policy.budget);
        assert!(sys.slept() > policy.budget - policy.max_delay);
    }

    #[test]
    fn does_not_retry_other_errors() {
        let sys = FakeSystem::new();
        let mut calls = 0;
        let r: SysResult<()> = with_retry(&sys, &RetryPolicy::default(), || {
            calls += 1;
            Err(SysError::AccessDenied)
        });
        assert_eq!(r, Err(SysError::AccessDenied));
        assert_eq!(calls, 1);
        assert_eq!(sys.slept(), Duration::ZERO);
    }
}
