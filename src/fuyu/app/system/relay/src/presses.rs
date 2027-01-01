use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use fuyu_system_relay::Shown;

const PRESS_FOR: Duration = Duration::from_secs(10);

struct Press {
    shown: Shown,
    holder: String,
    at: Instant,
}

#[derive(Default)]
pub struct Presses(Mutex<Vec<Press>>);

impl Presses {
    pub fn keep(&self, shown: Shown, holder: String) {
        let mut presses = self.lock();
        presses.retain(|press| press.shown.id != shown.id);
        presses.push(Press { shown, holder, at: Instant::now() });
    }

    pub fn take(&self, id: &str, digest: &str, holder: &str) -> bool {
        let mut presses = self.lock();
        presses.retain(|press| press.at.elapsed() < PRESS_FOR);
        let found = presses.iter().position(|press| press.shown.id == id && press.shown.digest == digest && press.holder == holder);
        found.map(|at| presses.remove(at)).is_some()
    }

    pub fn over(&self, id: &str) {
        self.lock().retain(|press| press.shown.id != id);
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Press>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub fn age_by(&self, by: Duration) {
        for press in self.lock().iter_mut() {
            press.at = press.at.checked_sub(by).unwrap_or(press.at);
        }
    }
}
