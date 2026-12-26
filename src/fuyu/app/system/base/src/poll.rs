use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use crate::subscription::Subscription;

type Task = Box<dyn FnMut() -> Option<Duration> + Send>;

struct Entry {
    due: Instant,
    task: Option<Task>,
}

#[derive(Default)]
struct State {
    tasks: BTreeMap<u64, Entry>,
    next: u64,
    running: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

#[derive(Clone, Default)]
pub struct Poller {
    shared: Arc<Shared>,
}

impl Poller {
    pub fn add(
        &self,
        first: Duration,
        task: impl FnMut() -> Option<Duration> + Send + 'static,
    ) -> Subscription {
        let id = {
            let mut state = lock(&self.shared);
            state.next += 1;
            let id = state.next;
            state.tasks.insert(
                id,
                Entry {
                    due: Instant::now() + first,
                    task: Some(Box::new(task)),
                },
            );
            if !state.running {
                state.running = true;
                let shared = Arc::clone(&self.shared);
                thread::Builder::new()
                    .name("fuyu-poll".into())
                    .spawn(move || run(&shared))
                    .expect("start the poll thread");
            }
            id
        };
        self.shared.wake.notify_all();
        let shared = Arc::clone(&self.shared);
        Subscription::new(move || {
            let removed = lock(&shared).tasks.remove(&id);
            drop(removed);
            shared.wake.notify_all();
        })
    }

    pub fn is_running(&self) -> bool {
        lock(&self.shared).running
    }
}

fn run(shared: &Shared) {
    let mut state = lock(shared);
    loop {
        let Some((id, due)) = state
            .tasks
            .iter()
            .map(|(id, entry)| (*id, entry.due))
            .min_by_key(|(_, due)| *due)
        else {
            state.running = false;
            return;
        };
        let now = Instant::now();
        if due > now {
            state = shared
                .wake
                .wait_timeout(state, due - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            continue;
        }
        let Some(mut task) = state.tasks.get_mut(&id).and_then(|entry| entry.task.take()) else {
            state.tasks.remove(&id);
            continue;
        };
        drop(state);
        let again = catch_unwind(AssertUnwindSafe(&mut task)).unwrap_or(None);
        state = lock(shared);
        match (state.tasks.get_mut(&id), again) {
            (Some(entry), Some(wait)) => {
                entry.due = Instant::now() + wait;
                entry.task = Some(task);
            }
            (_, again) => {
                if again.is_none() {
                    state.tasks.remove(&id);
                }
                drop(state);
                drop(task);
                state = lock(shared);
            }
        }
    }
}

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.state.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn wait_until(check: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if check() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn a_task_sets_its_own_next_interval_and_the_thread_stops_with_the_last_one() {
        let poller = Poller::default();
        let (give, take) = mpsc::channel();
        let mut left = 3;
        let subscription = poller.add(Duration::ZERO, move || {
            give.send(left).unwrap();
            left -= 1;
            (left > 0).then_some(Duration::from_millis(5))
        });
        let seen: Vec<i32> = take.iter().take(3).collect();
        assert_eq!(seen, [3, 2, 1]);
        assert!(wait_until(|| !poller.is_running()));
        drop(subscription);
    }

    #[test]
    fn dropping_the_subscription_stops_the_task_and_a_panic_ends_only_that_task() {
        let poller = Poller::default();
        let (give, take) = mpsc::channel();
        let broken = poller.add(Duration::ZERO, || panic!("broken task"));
        let steady = poller.add(Duration::ZERO, move || {
            let _ = give.send(());
            Some(Duration::from_millis(5))
        });
        assert_eq!(take.iter().take(3).count(), 3);
        drop(steady);
        assert!(wait_until(|| !poller.is_running()));
        drop(broken);
        let (give, take) = mpsc::channel();
        let again = poller.add(Duration::ZERO, move || {
            let _ = give.send(());
            None
        });
        assert!(take.recv_timeout(Duration::from_secs(5)).is_ok());
        drop(again);
    }
}
