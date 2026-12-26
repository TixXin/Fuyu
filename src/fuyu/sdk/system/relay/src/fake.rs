use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure};

use crate::{Asked, HookCommand, HookLine, Listen, Program, Relay, Respond, Vouch, code};

/// A relay for plugin tests: it keeps what was answered and never sends by itself. Like the real
/// one it lets a reply that allows through only after a press of the button sealed for it, unless
/// the plugin was [chosen](FakeRelay::choose) to answer for the user. `holders` is sent by the
/// test, with the plugin host's own `emit`.
#[derive(Default)]
pub struct FakeRelay {
    listens: Mutex<Vec<Listen>>,
    answered: Mutex<Vec<Respond>>,
    waiting: Mutex<Vec<Asked>>,
    refuse: Mutex<Option<&'static str>>,
    held_elsewhere: Mutex<bool>,
    chosen: Mutex<bool>,
    takers: Mutex<BTreeMap<String, String>>,
    vouched: Mutex<Vec<Vouch>>,
    program: Mutex<Option<String>>,
}

impl FakeRelay {
    /// Where the relay program is, with forward slashes, in place of the usual fake path.
    pub fn set_program(&self, path: &str) {
        *lock(&self.program) = Some(path.to_owned());
    }

    fn placed(&self) -> String {
        lock(&self.program).clone().unwrap_or_else(|| "C:/fuyu-home/bin/fuyu.exe".into())
    }

    /// What was listened to.
    pub fn listens(&self) -> Vec<Listen> {
        lock(&self.listens).clone()
    }

    /// Every accepted answer, oldest first.
    pub fn answered(&self) -> Vec<Respond> {
        lock(&self.answered).clone()
    }

    /// What `pending` answers.
    pub fn set_waiting(&self, waiting: Vec<Asked>) {
        *lock(&self.waiting) = waiting;
    }

    /// Fail `listen` as when another plugin takes these hooks already.
    pub fn hold_elsewhere(&self) {
        *lock(&self.held_elsewhere) = true;
    }

    /// The plugin that takes the hooks of an agent from here on; none leaves them to nobody.
    pub fn set_taker(&self, agent: &str, plugin: Option<&str>) {
        let mut takers = lock(&self.takers);
        match plugin {
            Some(plugin) => takers.insert(agent.to_owned(), plugin.to_owned()),
            None => takers.remove(agent),
        };
    }

    /// Every `vouch` asked so far.
    pub fn vouched(&self) -> Vec<Vouch> {
        lock(&self.vouched).clone()
    }

    /// The user chose this plugin to answer for them.
    pub fn choose(&self) {
        *lock(&self.chosen) = true;
    }

    /// Fail the next answers with this code, such as [`code::AWAY`]; none accepts them again.
    pub fn refuse(&self, code: Option<&'static str>) {
        *lock(&self.refuse) = code;
    }
}

impl Relay for FakeRelay {
    fn listen(&self, _caller: Caller, request: Listen) -> BoxFuture<'_, Result<(), Failure>> {
        lock(&self.listens).push(request);
        let held = *lock(&self.held_elsewhere);
        Box::pin(async move { if held { Err(Failure::new(code::TAKEN, "held by another plugin")) } else { Ok(()) } })
    }

    fn pending(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Asked>, Failure>> {
        let waiting = lock(&self.waiting).clone();
        Box::pin(async { Ok(waiting) })
    }

    fn respond(&self, caller: Caller, request: Respond) -> BoxFuture<'_, Result<(), Failure>> {
        let refused = *lock(&self.refuse);
        let done = match refused {
            Some(code) => Err(Failure::new(code, "refused by the fake relay")),
            None if lock(&self.answered).iter().any(|answer| answer.id == request.id) => {
                Err(Failure::new(code::SETTLED, "answered already"))
            }
            None if request.reply.allows()
                && !*lock(&self.chosen)
                && !caller.click.is_some_and(|click| click.take(&request.seal())) =>
            {
                Err(Failure::new(code::NOT_USER, "no press of the button sealed for this answer"))
            }
            None => {
                lock(&self.answered).push(request);
                Ok(())
            }
        };
        Box::pin(async { done })
    }

    fn hook_line(&self, _caller: Caller, request: HookLine) -> BoxFuture<'_, Result<HookCommand, Failure>> {
        let program = self.placed().replace('\'', "'\\''");
        let command = format!("'{program}' relay {}", request.args.join(" "));
        Box::pin(async { Ok(HookCommand { command, bash: true }) })
    }

    fn program(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Program, Failure>> {
        let path = self.placed();
        Box::pin(async { Ok(Program { path, installed: true }) })
    }

    fn holds(&self, _caller: Caller, request: Vouch) -> BoxFuture<'_, Result<bool, Failure>> {
        let held = lock(&self.takers).get(&request.agent).is_some_and(|taker| *taker == request.plugin);
        Box::pin(async move { Ok(held) })
    }

    fn vouch(&self, _caller: Caller, request: Vouch) -> BoxFuture<'_, Result<bool, Failure>> {
        let may = lock(&self.takers).get(&request.agent).is_none_or(|taker| *taker == request.plugin);
        lock(&self.vouched).push(request);
        Box::pin(async move { Ok(may) })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
