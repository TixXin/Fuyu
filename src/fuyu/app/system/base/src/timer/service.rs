use std::sync::Arc;

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::timer::{After, At, Cancel, Every, Now, Timer as Contract};

use super::Timer;
use crate::Result;

pub struct TimerService(pub Arc<Timer>);

impl Contract for TimerService {
    fn at(&self, caller: Caller, request: At) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        answer(self.0.at(owner(&caller), request))
    }

    fn after(&self, caller: Caller, request: After) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        answer(self.0.after(owner(&caller), request))
    }

    fn every(&self, caller: Caller, request: Every) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        answer(self.0.every(owner(&caller), request))
    }

    fn cancel(&self, caller: Caller, request: Cancel) -> BoxFuture<'_, std::result::Result<bool, Failure>> {
        answer(self.0.cancel(owner(&caller), &request))
    }

    fn now(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, std::result::Result<Now, Failure>> {
        answer(Ok(self.0.now()))
    }
}

fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

fn answer<'a, T: Send + 'a>(result: Result<T>) -> BoxFuture<'a, std::result::Result<T, Failure>> {
    Box::pin(std::future::ready(result.map_err(Failure::from)))
}
