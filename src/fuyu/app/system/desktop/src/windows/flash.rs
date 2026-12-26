use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use fuyu_system_desktop::windows::Window;

const BETWEEN: Duration = Duration::from_secs(1);

pub type Told = Box<dyn Fn(Window) + Send + Sync>;

#[derive(Default)]
pub struct Gate(Mutex<HashMap<u64, Instant>>);

impl Gate {
    pub fn lets(&self, window: u64, now: Instant) -> bool {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        last.retain(|_, at| now.duration_since(*at) < BETWEEN);
        if last.contains_key(&window) {
            return false;
        }
        last.insert(window, now);
        true
    }
}
