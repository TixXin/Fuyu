use std::{sync::Arc, time::Duration};

use fuyu_system_base::{
    BoxFuture, Caller, Failure, Out,
    timer::{Acted, After, At, Cancel, Due, Every, Now, SERVICE, Timer as Contract, Wait, event},
};
use serde::{Serialize, de::DeserializeOwned};

use super::Timer;
use crate::{Result, events::Streams, flow::Flow};

pub type Sleep = Arc<dyn Fn(Duration) -> BoxFuture<'static, ()> + Send + Sync>;

const LONGEST_WAIT: Duration = Duration::from_secs(3600);

pub struct TimerService {
    pub timer: Arc<Timer>,
    pub sleep: Sleep,
    pub streams: Streams,
}

impl TimerService {
    pub fn due(&self, caller: Caller, out: Out<Due>) -> Flow {
        self.listen(&caller, event::DUE, out)
    }

    pub fn acted(&self, caller: Caller, out: Out<Acted>) -> Flow {
        self.listen(&caller, event::ACTED, out)
    }

    pub fn clock(&self, caller: Caller, out: Out<Now>) -> Flow {
        self.listen(&caller, event::CLOCK, out)
    }

    fn listen<T>(&self, caller: &Caller, name: &str, out: Out<T>) -> Flow
    where
        T: Serialize + DeserializeOwned + Send + 'static,
    {
        let timer = Arc::clone(&self.timer);
        self.streams
            .listen(owner(caller), SERVICE, name, out, move || timer.resume())
    }
}

impl Contract for TimerService {
    fn at(&self, caller: Caller, request: At) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        answer(self.timer.at(owner(&caller), request))
    }

    fn after(
        &self,
        caller: Caller,
        request: After,
    ) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        answer(self.timer.after(owner(&caller), request))
    }

    fn ensure(
        &self,
        caller: Caller,
        request: After,
    ) -> BoxFuture<'_, std::result::Result<bool, Failure>> {
        answer(self.timer.ensure(owner(&caller), request))
    }

    fn every(
        &self,
        caller: Caller,
        request: Every,
    ) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        answer(self.timer.every(owner(&caller), request))
    }

    fn cancel(
        &self,
        caller: Caller,
        request: Cancel,
    ) -> BoxFuture<'_, std::result::Result<bool, Failure>> {
        answer(self.timer.cancel(owner(&caller), &request))
    }

    fn wait(
        &self,
        _caller: Caller,
        request: Wait,
    ) -> BoxFuture<'_, std::result::Result<(), Failure>> {
        let time = Duration::from_millis(request.millis);
        if time > LONGEST_WAIT {
            let failure = Failure::new(Failure::BAD_PARAMS, "a wait is one hour at most");
            return Box::pin(std::future::ready(Err(failure)));
        }
        let over = (self.sleep)(time);
        Box::pin(async move {
            over.await;
            Ok(())
        })
    }

    fn now(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, std::result::Result<Now, Failure>> {
        answer(Ok(self.timer.now()))
    }
}

fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

fn answer<'a, T: Send + 'a>(result: Result<T>) -> BoxFuture<'a, std::result::Result<T, Failure>> {
    Box::pin(std::future::ready(result.map_err(Failure::from)))
}
