use std::{
    process::Child,
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::{Duration, Instant},
};

use tokio::sync::watch;

use crate::{leftover::Alive, lock};

pub const DYING: usize = 2;
const FAREWELL: Duration = Duration::from_secs(3);
const PATIENCE: Duration = Duration::from_millis(500);
const LOOK_AGAIN: Duration = Duration::from_millis(50);

pub struct Dying {
    count: watch::Sender<usize>,
    idle: (Mutex<usize>, Condvar),
}

impl Default for Dying {
    fn default() -> Self {
        Self {
            count: watch::Sender::new(0),
            idle: (Mutex::new(0), Condvar::new()),
        }
    }
}

fn leaves(child: &mut Child) -> bool {
    let by = Instant::now() + FAREWELL;
    while Instant::now() < by {
        if !matches!(child.try_wait(), Ok(None)) {
            return true;
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    false
}

impl Dying {
    pub fn see_off(
        self: &Arc<Self>,
        child: Child,
        politely: bool,
        active: std::collections::HashMap<u32, Alive>,
    ) {
        *lock(&self.idle.0) += 1;
        self.count.send_modify(|count| *count += 1);
        let own = Arc::clone(self);
        let held = Arc::new(std::sync::Mutex::new(Some((child, active))));
        let wait = move || {
            let Some((mut child, active)) = lock(&held).take() else {
                return;
            };
            if !politely || !leaves(&mut child) {
                drop(child.kill());
            }
            while child.wait().is_err() {
                std::thread::sleep(LOOK_AGAIN);
            }
            drop(active);
            {
                let mut left = lock(&own.idle.0);
                *left = left.saturating_sub(1);
                if *left == 0 {
                    own.idle.1.notify_all();
                }
            }
            own.count.send_modify(|count| *count -= 1);
        };
        let started = std::thread::Builder::new()
            .name("sandbox-reap".into())
            .spawn(wait.clone());
        if started.is_err() {
            wait();
        }
    }

    pub async fn full(self: &Arc<Self>) -> bool {
        let room = Arc::clone(self).room();
        tokio::time::timeout(PATIENCE, room).await.is_err()
    }

    pub async fn room(self: Arc<Self>) {
        let mut count = self.count.subscribe();
        drop(count.wait_for(|count| *count < DYING).await);
    }

    pub fn wait_empty(&self, limit: Duration) {
        let by = Instant::now() + limit;
        let mut left = lock(&self.idle.0);
        while *left > 0 {
            let Some(room) = by.checked_duration_since(Instant::now()) else {
                break;
            };
            let (guard, timeout) = self
                .idle
                .1
                .wait_timeout(left, room)
                .unwrap_or_else(PoisonError::into_inner);
            left = guard;
            if timeout.timed_out() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    fn endless() -> Child {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("ping");
            command.args(["-n", "60", "127.0.0.1"]);
            command
        } else {
            let mut command = Command::new("sleep");
            command.arg("60");
            command
        };
        command.stdout(Stdio::null()).spawn().unwrap()
    }

    #[tokio::test]
    async fn a_process_counts_until_it_is_really_gone() {
        let dying = Arc::new(Dying::default());
        assert!(!dying.full().await);
        let children: Vec<Child> = (0..DYING).map(|_| endless()).collect();
        let began = Instant::now();
        for child in children {
            dying.see_off(child, true, Default::default());
        }
        assert!(dying.full().await);
        Arc::clone(&dying).room().await;
        assert!((3..20).contains(&began.elapsed().as_secs()));
        let child = endless();
        let began = Instant::now();
        dying.see_off(child, false, Default::default());
        while *dying.count.borrow() > 0 {
            tokio::time::sleep(LOOK_AGAIN).await;
        }
        assert!(began.elapsed() < Duration::from_secs(3));
    }
}
