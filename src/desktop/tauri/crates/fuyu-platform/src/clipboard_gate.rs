#[cfg(any(target_os = "macos", test))]
use std::{
    sync::{Condvar, Mutex, PoisonError},
    thread::{self, ThreadId},
};
use std::time::Duration;

const WAIT: Duration = Duration::from_millis(1_000);

#[cfg(any(target_os = "macos", test))]
struct Gate {
    holder: Mutex<Option<(ThreadId, usize)>>,
    freed: Condvar,
}

#[cfg(any(target_os = "macos", test))]
struct Pass<'a>(&'a Gate);

#[cfg(any(target_os = "macos", test))]
impl Gate {
    const fn new() -> Self {
        Self { holder: Mutex::new(None), freed: Condvar::new() }
    }

    fn enter(&self, limit: Duration) -> Option<Pass<'_>> {
        let me = thread::current().id();
        let holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        let is_taken = |holder: &mut Option<(ThreadId, usize)>| holder.is_some_and(|(owner, _)| owner != me);
        let (mut holder, waited) = self.freed.wait_timeout_while(holder, limit, is_taken).unwrap_or_else(PoisonError::into_inner);
        if waited.timed_out() && is_taken(&mut holder) {
            return None;
        }
        let depth = holder.map_or(0, |(_, depth)| depth);
        *holder = Some((me, depth + 1));
        Some(Pass(self))
    }
}

#[cfg(any(target_os = "macos", test))]
impl Drop for Pass<'_> {
    fn drop(&mut self) {
        let mut holder = self.0.holder.lock().unwrap_or_else(PoisonError::into_inner);
        *holder = holder.filter(|(_, depth)| *depth > 1).map(|(owner, depth)| (owner, depth - 1));
        if holder.is_none() {
            self.0.freed.notify_one();
        }
    }
}

pub fn exclusively<T>(work: impl FnOnce() -> T) -> Option<T> {
    exclusively_within(WAIT, work)
}

#[cfg(target_os = "macos")]
pub fn exclusively_within<T>(limit: Duration, work: impl FnOnce() -> T) -> Option<T> {
    static GATE: Gate = Gate::new();
    let _pass = GATE.enter(limit)?;
    Some(work())
}

#[cfg(not(target_os = "macos"))]
pub fn exclusively_within<T>(_limit: Duration, work: impl FnOnce() -> T) -> Option<T> {
    Some(work())
}

#[cfg(test)]
mod tests {
    use super::Gate;
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        thread,
        time::{Duration, Instant},
    };

    const LONG: Duration = Duration::from_secs(20);
    const SHORT: Duration = Duration::from_millis(30);

    #[test]
    fn only_one_thread_is_inside_at_a_time() {
        let gate = Gate::new();
        let inside = AtomicUsize::new(0);
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..500 {
                        let pass = gate.enter(LONG);
                        assert!(pass.is_some());
                        assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0);
                        thread::yield_now();
                        inside.fetch_sub(1, Ordering::SeqCst);
                    }
                });
            }
        });
    }

    #[test]
    fn waiting_ends_when_the_one_inside_is_stuck() {
        let gate = Gate::new();
        let _stuck = gate.enter(LONG);
        let waited = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let started = Instant::now();
                    assert!(gate.enter(SHORT).is_none());
                    started.elapsed()
                })
                .join()
                .unwrap()
        });
        assert!(waited >= SHORT && waited < LONG);
    }

    #[test]
    fn the_same_thread_may_enter_again_and_leaves_only_with_the_last_pass() {
        let gate = Gate::new();
        let outer = gate.enter(SHORT);
        let inner = gate.enter(SHORT);
        assert!(outer.is_some() && inner.is_some());
        let other_gets_in = || thread::scope(|scope| scope.spawn(|| gate.enter(SHORT).is_some()).join().unwrap());
        assert!(!other_gets_in());
        drop(inner);
        assert!(!other_gets_in());
        drop(outer);
        assert!(other_gets_in());
    }

    #[test]
    fn a_panic_inside_lets_the_next_one_in() {
        let gate = Gate::new();
        let failed = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _pass = gate.enter(LONG);
                    panic!("inside");
                })
                .join()
        });
        assert!(failed.is_err());
        assert!(gate.enter(SHORT).is_some());
    }
}
