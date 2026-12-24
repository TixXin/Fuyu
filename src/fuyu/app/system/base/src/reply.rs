use fuyu_api::{BoxFuture, Caller, Failure};

use crate::Result;

pub fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

pub fn reply<'a, T: Send + 'a>(
    result: Result<T>,
) -> BoxFuture<'a, std::result::Result<T, Failure>> {
    Box::pin(std::future::ready(result.map_err(Failure::from)))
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
        assert_eq!((failure.code.as_str(), failure.message.as_str()), ("busy", "full"));
        assert_eq!(owner(&Caller::default()), "");
    }
}
