use app_system_base::{events::Streams, flow::Flow, reply::in_background};
use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_relay::{
    Asked, Gone, HookCommand, HookLine, Listen, Phone, Program, Relay as Contract, Respond, SERVICE, Shown, Told, Vouch,
    event,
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

    fn slowly<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Relay) -> Result<T, Failure> + Send + 'static,
    ) -> BoxFuture<'static, Result<T, Failure>> {
        let relay = self.relay.clone();
        let done = in_background(move || Ok(work(&relay)));
        Box::pin(async move { done.await? })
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
        answer(Ok(Program::new(program::shown(&path), path.is_file())))
    }

    fn vouch(&self, caller: Caller, request: Vouch) -> BoxFuture<'_, Result<bool, Failure>> {
        answer(Ok(self.relay.vouch(owner(&caller), request)))
    }

    fn holds(&self, _caller: Caller, request: Vouch) -> BoxFuture<'_, Result<bool, Failure>> {
        answer(Ok(self.relay.holds(request)))
    }

    fn phones(&self, caller: Caller, request: Vec<Phone>) -> BoxFuture<'_, Result<(), Failure>> {
        self.slowly(move |relay| relay.0.phones.told(&caller, request))
    }

    fn number(&self, caller: Caller, request: Shown) -> BoxFuture<'_, Result<u64, Failure>> {
        self.slowly(move |relay| relay.number(&caller, request))
    }

    fn is_phone(&self, caller: Caller, _request: ()) -> BoxFuture<'_, Result<bool, Failure>> {
        self.slowly(move |relay| Ok(relay.0.phones.is_phone(&caller)))
    }

    fn by_press(&self, caller: Caller, request: Shown) -> BoxFuture<'_, Result<(), Failure>> {
        answer(self.relay.by_press(&caller, request))
    }

    fn by_phone(&self, caller: Caller, request: Shown) -> BoxFuture<'_, Result<String, Failure>> {
        self.slowly(move |relay| relay.by_phone(&caller, &request))
    }
}

fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

fn answer<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(std::future::ready(result))
}
