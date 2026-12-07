use std::time::{Duration, Instant};

pub(super) const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
pub(super) const MAX_BACKOFF: Duration = Duration::from_secs(60);
pub(super) const STABLE_CONNECTION_RESET: Duration = Duration::from_secs(30);
pub(super) const EVENT_MAX_CONSECUTIVE_RETRIES: u32 = 8;

const RPC_DISCONNECT_HRESULTS: [u32; 11] = [
    0x8001_0108,
    0x8007_06BA,
    0x8007_06BE,
    0x8007_06BF,
    0x8001_0105,
    0x8001_0007,
    0x8001_0012,
    0x8007_0426,
    0x8007_045B,
    0x8000_0013,
    0x8004_01FD,
];

pub(super) fn is_rpc_disconnect_hresult(code: i32) -> bool {
    RPC_DISCONNECT_HRESULTS.contains(&(code as u32))
}

pub(super) fn is_rpc_disconnect_error(error: &windows::core::Error) -> bool {
    is_rpc_disconnect_hresult(error.code().0)
}

#[derive(Debug, Clone)]
pub(super) struct MediaCallError {
    pub(super) message: String,
    pub(super) disconnected: bool,
}

impl MediaCallError {
    pub(super) fn from_win(context: &str, error: windows::core::Error) -> Self {
        let disconnected = is_rpc_disconnect_error(&error);
        Self {
            message: format!("{context}: {error}"),
            disconnected,
        }
    }

    pub(super) fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            disconnected: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BackoffPolicy {
    pub(super) initial: Duration,
    pub(super) max_delay: Duration,
    pub(super) max_attempts: Option<u32>,
    pub(super) stable_reset: Duration,
}

pub(super) const EVENT_WATCHER_POLICY: BackoffPolicy = BackoffPolicy {
    initial: INITIAL_BACKOFF,
    max_delay: MAX_BACKOFF,
    max_attempts: Some(EVENT_MAX_CONSECUTIVE_RETRIES),
    stable_reset: STABLE_CONNECTION_RESET,
};

pub(super) const MANAGER_POLICY: BackoffPolicy = BackoffPolicy {
    initial: INITIAL_BACKOFF,
    max_delay: MAX_BACKOFF,
    max_attempts: None,
    stable_reset: STABLE_CONNECTION_RESET,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RetryDecision {
    RetryAfter { attempt: u32, delay: Duration },
    Exhausted { attempts: u32 },
}

pub(super) struct ReconnectBackoff {
    policy: BackoffPolicy,
    attempts: u32,
    connected_at: Option<Instant>,
    retry_at: Option<Instant>,
}

impl ReconnectBackoff {
    pub(super) fn new(policy: BackoffPolicy) -> Self {
        Self {
            policy,
            attempts: 0,
            connected_at: None,
            retry_at: None,
        }
    }

    pub(super) fn on_connected(&mut self, now: Instant) {
        self.connected_at = Some(now);
        self.retry_at = None;
    }

    pub(super) fn was_stable(&self, now: Instant) -> bool {
        self.connected_at
            .is_some_and(|since| now.saturating_duration_since(since) >= self.policy.stable_reset)
    }

    pub(super) fn is_cooling_down(&self, now: Instant) -> bool {
        self.retry_at.is_some_and(|until| now < until)
    }

    pub(super) fn attempts(&self) -> u32 {
        self.attempts
    }

    pub(super) fn on_failure(&mut self, now: Instant) -> RetryDecision {
        if self.was_stable(now) {
            self.attempts = 0;
        }
        self.connected_at = None;
        let next_attempt = self.attempts.saturating_add(1);
        if self
            .policy
            .max_attempts
            .is_some_and(|limit| next_attempt > limit)
        {
            self.retry_at = None;
            return RetryDecision::Exhausted {
                attempts: self.attempts,
            };
        }
        let delay = self.delay_for_attempt(next_attempt);
        self.attempts = next_attempt;
        self.retry_at = Some(now + delay);
        RetryDecision::RetryAfter {
            attempt: next_attempt,
            delay,
        }
    }

    fn delay_for_attempt(&self, attempt: u32) -> Duration {
        let shift = attempt.saturating_sub(1).min(30);
        let factor = 1u32 << shift;
        self.policy
            .initial
            .checked_mul(factor)
            .map_or(self.policy.max_delay, |delay| {
                delay.min(self.policy.max_delay)
            })
    }
}

pub(super) struct ManagerSlot<M> {
    handle: Option<M>,
    backoff: ReconnectBackoff,
    immediate_retry_used: bool,
}

impl<M> Default for ManagerSlot<M> {
    fn default() -> Self {
        Self::new(MANAGER_POLICY)
    }
}

impl<M> ManagerSlot<M> {
    pub(super) fn new(policy: BackoffPolicy) -> Self {
        Self {
            handle: None,
            backoff: ReconnectBackoff::new(policy),
            immediate_retry_used: false,
        }
    }

    pub(super) fn invalidate(&mut self, now: Instant) -> bool {
        let had_handle = self.handle.take().is_some();
        let stable = self.backoff.was_stable(now);
        if had_handle && (stable || (!self.immediate_retry_used && self.backoff.attempts() == 0)) {
            self.backoff.connected_at = None;
            self.backoff.attempts = 0;
            self.backoff.retry_at = None;
            self.immediate_retry_used = true;
            return true;
        }
        self.backoff.on_failure(now);
        false
    }
}

impl<M: Clone> ManagerSlot<M> {
    pub(super) fn get_or_connect<E>(
        &mut self,
        now: Instant,
        cooling_down_error: impl FnOnce() -> E,
        connect: impl FnOnce() -> Result<M, E>,
    ) -> Result<M, E> {
        if let Some(existing) = self.handle.as_ref() {
            if self.backoff.was_stable(now) {
                self.backoff.attempts = 0;
                self.immediate_retry_used = false;
            }
            return Ok(existing.clone());
        }
        if self.backoff.is_cooling_down(now) {
            return Err(cooling_down_error());
        }
        match connect() {
            Ok(manager) => {
                self.backoff.on_connected(now);
                self.handle = Some(manager.clone());
                Ok(manager)
            }
            Err(error) => {
                self.backoff.on_failure(now);
                Err(error)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WatchOutcome {
    Stopped,
    Disconnected {
        reason: String,
        connected_at: Option<Instant>,
    },
}

pub(super) fn run_reconnect_loop(
    policy: BackoffPolicy,
    mut run_once: impl FnMut(u32) -> WatchOutcome,
    mut wait_or_stop: impl FnMut(Duration) -> bool,
    mut now: impl FnMut() -> Instant,
    mut on_retry: impl FnMut(u32, Duration, &str),
    mut on_exhausted: impl FnMut(u32, &str),
) {
    let mut backoff = ReconnectBackoff::new(policy);
    loop {
        match run_once(backoff.attempts()) {
            WatchOutcome::Stopped => break,
            WatchOutcome::Disconnected {
                reason,
                connected_at,
            } => {
                if let Some(since) = connected_at {
                    backoff.on_connected(since);
                }
                match backoff.on_failure(now()) {
                    RetryDecision::RetryAfter { attempt, delay } => {
                        on_retry(attempt, delay, &reason);
                        if wait_or_stop(delay) {
                            break;
                        }
                    }
                    RetryDecision::Exhausted { attempts } => {
                        on_exhausted(attempts, &reason);
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "reconnect_tests.rs"]
mod tests;
