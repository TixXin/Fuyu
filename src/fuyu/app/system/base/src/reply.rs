use std::{
    io,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use fuyu_system_base::{BoxFuture, Caller, Failure};

use crate::{Error, Result, oneshot, subscription::Subscription};

pub fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

pub fn reply<'a, T: Send + 'a>(
    result: Result<T>,
) -> BoxFuture<'a, std::result::Result<T, Failure>> {
    Box::pin(std::future::ready(result.map_err(Failure::from)))
}

pub fn in_background<'a, T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> BoxFuture<'a, std::result::Result<T, Failure>> {
    let (give, take) = oneshot::channel();
    let spawned = thread::Builder::new()
        .name("fuyu-call".into())
        .spawn(move || give.send(work()));
    Box::pin(async move {
        let result = match spawned {
            Ok(_) => take
                .await
                .unwrap_or_else(|| Err(Error::failed("the call did not finish"))),
            Err(error) => Err(Error::failed(error.to_string())),
        };
        result.map_err(Failure::from)
    })
}

pub fn within_time<'a, T: Send + 'static>(
    budget: Duration,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> BoxFuture<'a, std::result::Result<T, Failure>> {
    timed(Instant::now() + budget, work)
}

fn timed<'a, T: Send + 'static>(
    deadline: Instant,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> BoxFuture<'a, std::result::Result<T, Failure>> {
    in_background(move || {
        let (give, take) = mpsc::channel();
        thread::Builder::new()
            .name("fuyu-work".into())
            .spawn(move || give.send(work()))
            .map_err(|error| Error::failed(error.to_string()))?;
        let budget = deadline.saturating_duration_since(Instant::now());
        take.recv_timeout(budget).unwrap_or_else(|error| {
            Err(match error {
                mpsc::RecvTimeoutError::Timeout => Error::timeout("the call took too long"),
                mpsc::RecvTimeoutError::Disconnected => Error::failed("the call did not finish"),
            })
        })
    })
}

#[derive(Clone, Default)]
pub struct Call {
    stop: Option<Arc<AtomicBool>>,
    deadline: Option<Instant>,
}

impl Call {
    pub fn check(&self) -> Result<()> {
        if self.deadline.is_some_and(|end| Instant::now() >= end) {
            return Err(Error::timeout("the call took too long"));
        }
        if self
            .stop
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
        {
            return Err(Error::gone("the call was cancelled"));
        }
        Ok(())
    }

    pub fn check_io(&self) -> io::Result<()> {
        self.check()
            .map_err(|error| io::Error::new(io::ErrorKind::TimedOut, error.message))
    }
}

pub struct Calls {
    limit: usize,
    per_owner: usize,
    active: Mutex<Vec<(String, Weak<AtomicBool>)>>,
}

impl Calls {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            per_owner: limit,
            active: Mutex::default(),
        }
    }

    pub fn with_per_owner(mut self, per_owner: usize) -> Self {
        self.per_owner = per_owner.clamp(1, self.limit.max(1));
        self
    }

    pub fn release(&self, owner: &str) {
        let active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        for (who, stop) in active.iter() {
            if who == owner
                && let Some(stop) = stop.upgrade()
            {
                stop.store(true, Ordering::Release);
            }
        }
    }

    pub fn run<T: Send + 'static>(
        &self,
        owner: &str,
        budget: Duration,
        work: impl FnOnce(Call) -> Result<T> + Send + 'static,
    ) -> BoxFuture<'static, std::result::Result<T, Failure>> {
        let deadline = Instant::now() + budget;
        let stop = Arc::new(AtomicBool::new(false));
        let weak = Arc::downgrade(&stop);
        {
            let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
            active.retain(|(_, call)| call.strong_count() != 0);
            if active.len() >= self.limit
                || active.iter().filter(|(who, _)| who == owner).count() >= self.per_owner
            {
                return reply(Err(Error::busy("too many calls are still running")));
            }
            active.push((owner.to_owned(), weak.clone()));
        }
        let cancel = Subscription::new(move || {
            if let Some(stop) = weak.upgrade() {
                stop.store(true, Ordering::Release);
            }
        });
        let call = Call {
            stop: Some(stop),
            deadline: Some(deadline),
        };
        let result = timed(deadline, move || {
            call.check()?;
            let result = work(call.clone());
            call.check()?;
            result
        });
        Box::pin(async move {
            let _cancel = cancel;
            result.await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    #[test]
    fn a_result_is_answered_at_once_and_an_error_keeps_its_code() {
        let mut context = Context::from_waker(Waker::noop());
        let mut failed = pin!(reply::<()>(Err(Error::busy("full"))));
        let Poll::Ready(Err(failure)) = failed.as_mut().poll(&mut context) else {
            panic!("not answered");
        };
        assert_eq!(
            (failure.code.as_str(), failure.message.as_str()),
            ("busy", "full")
        );
        assert_eq!(owner(&Caller::default()), "");
    }

    #[test]
    fn work_that_takes_too_long_is_given_up_on() {
        let slow = oneshot::wait(within_time(Duration::from_millis(20), || {
            thread::sleep(Duration::from_secs(2));
            Ok(())
        }));
        assert_eq!(
            slow.err().map(|failure| failure.code),
            Some("timeout".into())
        );
        let quick = oneshot::wait(within_time(Duration::from_secs(10), || Ok(7)));
        assert_eq!(quick.ok(), Some(7));
    }

    #[test]
    fn abandoned_work_keeps_its_slot_and_cannot_publish_the_temporary_file() {
        use crate::{replace, test_dir::TestDir};
        use std::{fs, io::Write};

        let dir = TestDir::new("cancel-publish");
        let path = dir.join("kept");
        fs::write(&path, b"old").unwrap();
        let target = path.clone();
        let calls = Calls::new(1);
        let budget = Duration::from_secs(10);
        let (ready, started) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        let (done, ended) = mpsc::channel();
        let pending = calls.run("a", budget, move |call| {
            let result = replace::publish(&target, false, true, &call, |file| {
                file.write_all(b"late")?;
                ready.send(()).unwrap();
                paused.recv().unwrap();
                Ok(())
            });
            done.send(result).unwrap();
            Ok(())
        });
        started.recv_timeout(budget).unwrap();
        drop(pending);
        let full = oneshot::wait(calls.run("b", budget, |_| Ok(()))).unwrap_err();
        assert_eq!(full.code, "busy");
        resume.send(()).unwrap();
        assert!(ended.recv_timeout(budget).unwrap().is_err());
        assert_eq!(fs::read(path).unwrap(), b"old");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn an_expired_call_cannot_finish_a_move_even_without_a_waiter() {
        use crate::{replace, test_dir::TestDir};
        use std::fs;

        let dir = TestDir::new("expired-move");
        let (from, to) = (dir.join("source"), dir.join("destination"));
        fs::write(&from, b"source").unwrap();
        fs::write(&to, b"kept").unwrap();
        let call = Call {
            deadline: Some(Instant::now()),
            ..Call::default()
        };
        let error = replace::move_to(&from, &to, true, &call).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(fs::read(from).unwrap(), b"source");
        assert_eq!(fs::read(to).unwrap(), b"kept");
    }

    #[test]
    fn slow_work_runs_elsewhere_and_a_crash_in_it_is_reported() {
        let here = thread::current().id();
        let elsewhere = oneshot::wait(in_background(move || Ok(thread::current().id() != here)));
        assert_eq!(elsewhere.ok(), Some(true));
        let crashed = oneshot::wait(in_background::<()>(|| panic!("on purpose")));
        assert_eq!(
            crashed.err().map(|failure| failure.code),
            Some("failed".into())
        );
    }

    #[test]
    fn one_plugin_cannot_take_every_slot_when_per_owner_is_bounded() {
        let calls = Calls::new(4).with_per_owner(2);
        let budget = Duration::from_secs(10);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Arc::new(Mutex::new(release_rx));
        let mut held = Vec::new();
        for _ in 0..2 {
            let started = started_tx.clone();
            let release = Arc::clone(&release_rx);
            held.push(calls.run("a", budget, move |_| {
                started.send(()).unwrap();
                let _ = release.lock().unwrap().recv();
                Ok(())
            }));
        }
        for _ in 0..2 {
            started_rx.recv_timeout(budget).unwrap();
        }
        let own_full = oneshot::wait(calls.run("a", budget, |_| Ok(()))).unwrap_err();
        assert_eq!(own_full.code, "busy");
        assert_eq!(oneshot::wait(calls.run("b", budget, |_| Ok(9))).ok(), Some(9));
        for _ in 0..2 {
            let _ = release_tx.send(());
        }
        for job in held {
            oneshot::wait(job).unwrap();
        }
    }
}
