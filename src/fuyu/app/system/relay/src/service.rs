use app_system_base::{events::Streams, flow::Flow};
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_relay::{
    Asked, Gone, HookCommand, HookLine, Listen, Program, Relay as Contract, Respond, SERVICE, Told, Vouch, event,
};
use serde::{Serialize, de::DeserializeOwned};

use crate::{Relay, program};

pub struct RelayService {
    pub relay: Relay,
    pub streams: Streams,
}

impl RelayService {
    pub fn asked(&self, caller: Caller, out: Out<Asked>) -> Flow {
        self.hear(&caller, event::ASKED, out, || {})
    }

    pub fn told(&self, caller: Caller, out: Out<Told>) -> Flow {
        let (relay, owner) = (self.relay.clone(), owner(&caller).to_owned());
        self.hear(&caller, event::TOLD, out, move || relay.flush(&owner))
    }

    pub fn gone(&self, caller: Caller, out: Out<Gone>) -> Flow {
        self.hear(&caller, event::GONE, out, || {})
    }

    fn hear<T>(&self, caller: &Caller, name: &str, out: Out<T>, ready: impl FnOnce() + Send + 'static) -> Flow
    where
        T: Serialize + DeserializeOwned + Send + 'static,
    {
        self.streams.listen(owner(caller), SERVICE, name, out, ready)
    }
}

impl Contract for RelayService {
    fn listen(&self, caller: Caller, request: Listen) -> BoxFuture<'_, Result<(), Failure>> {
        answer(self.relay.listen(owner(&caller), request))
    }

    fn pending(&self, caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Asked>, Failure>> {
        answer(Ok(self.relay.pending(owner(&caller))))
    }

    fn respond(&self, caller: Caller, request: Respond) -> BoxFuture<'_, Result<(), Failure>> {
        answer(self.relay.respond(&caller, request))
    }

    fn hook_line(&self, _caller: Caller, request: HookLine) -> BoxFuture<'_, Result<HookCommand, Failure>> {
        answer(program::hook(self.relay.home(), &request.args))
    }

    fn program(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Program, Failure>> {
        let path = program::path(self.relay.home());
        answer(Ok(Program { installed: path.is_file(), path: program::shown(&path) }))
    }

    fn vouch(&self, caller: Caller, request: Vouch) -> BoxFuture<'_, Result<bool, Failure>> {
        answer(Ok(self.relay.vouch(owner(&caller), request)))
    }

    fn holds(&self, caller: Caller, request: Vouch) -> BoxFuture<'_, Result<bool, Failure>> {
        answer(Ok(self.relay.holds(owner(&caller), request)))
    }
}

fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

fn answer<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(std::future::ready(result))
}
