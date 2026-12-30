use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_agents::{
    Session,
    agents::{Agents, Key},
    approvals::{Approval, Verdict},
    harness::{Answered, Harness},
    jump::{Landed, Terminals},
};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};
use fuyu_system_data::fs::Fs;
use fuyu_system_machine::process::Process;
use fuyu_system_relay::Relay;

use crate::approvals::Waiting;
use crate::{Act, jump, vouch};

#[derive(Default)]
pub struct Mirror {
    pub known: Vec<Session>,
    pub choices: u64,
    pub cards: BTreeMap<String, Vec<Approval>>,
    pub waiting: BTreeMap<String, Waiting>,
    pub decided: BTreeMap<String, Verdict>,
    puts: u64,
    newest: BTreeMap<String, u64>,
}

pub type Shared = Arc<Mutex<Mirror>>;

pub fn lock(shared: &Shared) -> MutexGuard<'_, Mirror> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn found(shared: &Shared, key: &Key) -> Option<Session> {
    lock(shared)
        .known
        .iter()
        .find(|session| session.agent == key.agent && session.id == key.id)
        .cloned()
}

pub struct Server {
    pub shared: Shared,
    pub terminals: Arc<dyn Terminals>,
    pub relay: Arc<dyn Relay>,
    pub process: Arc<dyn Process>,
    pub fs: Arc<dyn Fs>,
    pub handle: Handle<Act>,
}

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Harness for Server {
    fn put(&self, caller: Caller, request: fuyu_contracts_agents::harness::Put) -> Reply<'_, ()> {
        let mut sessions = request.sessions;
        let Some(plugin) = caller.plugin().map(str::to_owned) else {
            let refused = Failure::new(Failure::BAD_PARAMS, "only a plugin has sessions");
            return Box::pin(std::future::ready(Err(refused)));
        };
        let turn = {
            let mut mirror = lock(&self.shared);
            mirror.puts += 1;
            let turn = mirror.puts;
            mirror.newest.insert(plugin.clone(), turn);
            turn
        };
        Box::pin(async move {
            loop {
                let choices = lock(&self.shared).choices;
                let mut vouched = sessions.clone();
                vouch::keep_vouched(&*self.relay, &plugin, &mut vouched).await?;
                if lock(&self.shared).choices == choices {
                    sessions = vouched;
                    break;
                }
            }
            if lock(&self.shared).newest.get(&plugin) == Some(&turn) {
                self.handle.post(Act::Put(plugin, sessions));
            }
            Ok(())
        })
    }

    fn approvals(&self, caller: Caller, request: fuyu_contracts_agents::harness::Approvals) -> Reply<'_, ()> {
        let cards = request.approvals;
        let Some(plugin) = caller.plugin().map(str::to_owned) else {
            let refused = Failure::new(Failure::BAD_PARAMS, "only a plugin has requests");
            return Box::pin(std::future::ready(Err(refused)));
        };
        Box::pin(self.cards_of(plugin, cards))
    }

    fn describe(&self, caller: Caller, about: fuyu_contracts_agents::harness::About) -> Reply<'_, ()> {
        if let Some(plugin) = caller.plugin() {
            self.handle.post(Act::About(plugin.to_owned(), about));
        }
        Box::pin(std::future::ready(Ok(())))
    }

    fn answered(&self, caller: Caller, answered: Answered) -> Reply<'_, ()> {
        if let Some(plugin) = caller.plugin() {
            self.heard(plugin, answered);
        }
        Box::pin(std::future::ready(Ok(())))
    }

    fn seen(&self, caller: Caller, request: fuyu_contracts_agents::harness::Seen) -> Reply<'_, ()> {
        let keys = request.keys;
        if let Some(plugin) = caller.plugin() {
            self.handle.post(Act::SeenBy(plugin.to_owned(), keys));
        }
        Box::pin(std::future::ready(Ok(())))
    }
}

impl Agents for Server {
    fn sessions(&self, _caller: Caller, (): ()) -> Reply<'_, Vec<Session>> {
        let known = lock(&self.shared).known.clone();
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
