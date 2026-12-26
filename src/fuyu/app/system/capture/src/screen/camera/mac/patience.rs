use std::{
    panic::resume_unwind,
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::Error;

const WAIT: Duration = Duration::from_secs(4);
const REST: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq)]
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
    pub fn gather<T: Send, R: Send>(
        &self,
        asked: Vec<Result<Receiver<Option<T>>, Missed>>,
        deadline: Instant,
        finish: impl Fn(usize, T) -> Result<R, Missed> + Sync,
    ) -> Vec<Result<R, Missed>> {
        let one = |index: usize, answer: Result<Receiver<Option<T>>, Missed>| {
            finish(index, self.wait(&answer?, deadline)?)
        };
        let one = &one;
        thread::scope(|scope| {
            let mut asked: Vec<_> = asked.into_iter().enumerate().collect();
            let last = asked.pop();
            let others: Vec<_> = asked
                .into_iter()
                .map(|(index, answer)| {
                    thread::Builder::new()
                        .name("fuyu-capture".into())
                        .spawn_scoped(scope, move || one(index, answer))
                })
                .collect();
            let last = last.map(|(index, answer)| one(index, answer));
            others
                .into_iter()
                .map(|other| match other {
                    Ok(other) => other.join().unwrap_or_else(|panic| resume_unwind(panic)),
                    Err(error) => Err(Error::failed(error.to_string()).into()),
                })
                .chain(last)
                .collect()
        })
    }
}
