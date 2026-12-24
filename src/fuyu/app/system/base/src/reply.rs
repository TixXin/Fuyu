use std::{sync::mpsc, thread, time::Duration};

use fuyu_system_base::{BoxFuture, Caller, Failure};

use crate::{Error, Result, oneshot};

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
    in_background(move || {
        let (give, take) = mpsc::channel();
        thread::Builder::new()
            .name("fuyu-work".into())
            .spawn(move || give.send(work()))
            .map_err(|error| Error::failed(error.to_string()))?;
        take.recv_timeout(budget).unwrap_or_else(|error| {
            Err(match error {
                mpsc::RecvTimeoutError::Timeout => Error::timeout("the call took too long"),
                mpsc::RecvTimeoutError::Disconnected => Error::failed("the call did not finish"),
            })
        })
    })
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
}
