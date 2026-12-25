use std::{
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use app_system_base::Error;

const WAIT: Duration = Duration::from_secs(4);
const REST: Duration = Duration::from_secs(2);

#[derive(Debug, PartialEq)]
pub(super) enum Missed {
    NotHere,
    Silent,
    Failed(Error),
}

impl From<Error> for Missed {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

pub(super) struct Patience {
    rests_until: Mutex<Option<Instant>>,
}

impl Patience {
    pub const fn new() -> Self {
        Self {
            rests_until: Mutex::new(None),
        }
    }

    pub fn begin(&self, now: Instant) -> Result<Instant, Missed> {
        let rests_until = *self.rests_until.lock().unwrap_or_else(PoisonError::into_inner);
        if rests_until.is_some_and(|until| now < until) {
            return Err(Missed::Silent);
        }
        Ok(now + WAIT)
    }

    pub fn wait<T>(&self, answer: &Receiver<Option<T>>, deadline: Instant) -> Result<T, Missed> {
        match answer.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Some(answer)) => Ok(answer),
            Ok(None) | Err(RecvTimeoutError::Disconnected) => {
                Err(Error::failed("the screen could not be read").into())
            }
            Err(RecvTimeoutError::Timeout) => {
                let mut rests_until =
                    self.rests_until.lock().unwrap_or_else(PoisonError::into_inner);
                *rests_until = Some(Instant::now() + REST);
                Err(Missed::Silent)
            }
        }
    }
}
