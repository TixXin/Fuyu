use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure};

use crate::{Asked, HookCommand, HookLine, Listen, Phone, Program, Relay, Respond, Shown, Vouch, code};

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
    phone: Mutex<bool>,
    tapped: Mutex<Option<String>>,
    passed: Mutex<Vec<Shown>>,
    pressed: Mutex<Vec<Shown>>,
    phones: Mutex<Vec<Phone>>,
    numbered: Mutex<Vec<Shown>>,
    no_numbers: Mutex<bool>,
}

impl FakeRelay {
    /// What `is_phone` answers from here on.
    pub fn set_phone(&self, is_phone: bool) {
        *lock(&self.phone) = is_phone;
    }

    /// A ticked phone of this name taps from here on; none lets no `by_phone` through.
    pub fn tap(&self, phone: Option<&str>) {
        *lock(&self.tapped) = phone.map(str::to_owned);
    }

    /// Every request `by_phone` let through.
    pub fn passed(&self) -> Vec<Shown> {
        lock(&self.passed).clone()
    }

    /// Every request `by_press` let through; the plugin that holds one may allow it once.
    pub fn pressed(&self) -> Vec<Shown> {
        lock(&self.pressed).clone()
    }

    /// As when the plugin this one is part of called `by_press` for this request.
    pub fn press(&self, shown: Shown) {
        lock(&self.pressed).push(shown);
    }

    fn take_press(&self, request: &Respond) -> bool {
        let mut pressed = lock(&self.pressed);
        let found = pressed.iter().position(|shown| shown.id == request.id && shown.digest == request.digest);
        found.map(|at| pressed.remove(at)).is_some()
    }

    /// `number` fails from here on.
    pub fn gives_no_numbers(&self) {
        *lock(&self.no_numbers) = true;
    }

    /// The phones last told.
    pub fn phones_told(&self) -> Vec<Phone> {
        lock(&self.phones).clone()
    }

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
                && !self.take_press(&request)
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

    fn phones(&self, _caller: Caller, phones: Vec<Phone>) -> BoxFuture<'_, Result<(), Failure>> {
        *lock(&self.phones) = phones;
        Box::pin(async { Ok(()) })
    }

    fn number(&self, _caller: Caller, shown: Shown) -> BoxFuture<'_, Result<u64, Failure>> {
        if *lock(&self.no_numbers) {
            return Box::pin(async { Err(Failure::new(code::UNKNOWN, "no such request")) });
        }
        let mut numbered = lock(&self.numbered);
        let at = numbered.iter().position(|one| *one == shown).unwrap_or_else(|| {
            numbered.push(shown);
            numbered.len() - 1
        });
        Box::pin(async move { Ok(700_000_000_001 + at as u64) })
    }

    fn is_phone(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<bool, Failure>> {
        let is_phone = *lock(&self.phone);
        Box::pin(async move { Ok(is_phone) })
    }

    fn by_phone(&self, _caller: Caller, shown: Shown) -> BoxFuture<'_, Result<String, Failure>> {
        let phone = lock(&self.tapped).clone();
        if phone.is_some() {
            lock(&self.passed).push(shown);
        }
        Box::pin(async move { phone.ok_or_else(|| Failure::new(code::NOT_USER, "no ticked phone asked for this")) })
    }

    fn by_press(&self, caller: Caller, shown: Shown) -> BoxFuture<'_, Result<(), Failure>> {
        let done = if caller.click.is_some_and(|click| click.take(&shown.seal())) {
            self.press(shown);
            Ok(())
        } else {
            Err(Failure::new(code::NOT_USER, "no press of the button sealed for this request"))
        };
        Box::pin(async { done })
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
