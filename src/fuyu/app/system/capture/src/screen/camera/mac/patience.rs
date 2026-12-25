use std::{
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(4);
const REST: Duration = Duration::from_secs(10);

pub(super) struct Patience {
    rests_until: Mutex<Option<Instant>>,
}

impl Patience {
    pub const fn new() -> Self {
        Self {
            rests_until: Mutex::new(None),
        }
    }

    pub fn begin(&self, now: Instant) -> Option<Instant> {
        let rests_until = *self.rests_until.lock().unwrap_or_else(PoisonError::into_inner);
        rests_until.is_none_or(|until| now >= until).then(|| now + WAIT)
    }

    pub fn wait<T>(&self, answer: &Receiver<Option<T>>, deadline: Instant) -> Option<T> {
        match answer.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => {
                let mut rests_until =
                    self.rests_until.lock().unwrap_or_else(PoisonError::into_inner);
                *rests_until = Some(Instant::now() + REST);
                None
            }
        }
    }
}
