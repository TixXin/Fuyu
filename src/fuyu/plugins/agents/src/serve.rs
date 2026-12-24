use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_agents::{
    Session,
    agents::{Agents, Key},
    harness::Harness,
    jump::{Landed, Terminals},
};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};

use crate::{Act, jump};

pub type Shared = Arc<Mutex<Vec<Session>>>;

pub fn lock(shared: &Shared) -> MutexGuard<'_, Vec<Session>> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn found(shared: &Shared, key: &Key) -> Option<Session> {
    lock(shared)
        .iter()
        .find(|session| session.agent == key.agent && session.id == key.id)
        .cloned()
}

pub struct Server {
    pub shared: Shared,
    pub terminals: Arc<dyn Terminals>,
    pub handle: Handle<Act>,
}

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Harness for Server {
    fn put(&self, caller: Caller, sessions: Vec<Session>) -> Reply<'_, ()> {
        let done = match caller.plugin() {
            Some(plugin) => {
                self.handle.post(Act::Put(plugin.to_owned(), sessions));
                Ok(())
            }
            None => Err(Failure::new(
                Failure::BAD_PARAMS,
                "only a plugin has sessions",
            )),
        };
        Box::pin(std::future::ready(done))
    }
}

impl Agents for Server {
    fn sessions(&self, _caller: Caller, (): ()) -> Reply<'_, Vec<Session>> {
        let known = lock(&self.shared).clone();
        Box::pin(std::future::ready(Ok(known)))
    }

    fn open(&self, _caller: Caller, key: Key) -> Reply<'_, Landed> {
        Box::pin(async move {
            let Some(session) = found(&self.shared, &key) else {
                return Ok(Landed::default());
            };
            self.handle.post(Act::Seen(key));
            self.terminals
                .jump(Caller::default(), jump::goto(&session))
                .await
        })
    }
}
