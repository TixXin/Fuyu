mod gate;
#[cfg(target_os = "macos")]
mod mac;
mod phones;
mod presses;
mod program;
mod service;
mod state;
#[cfg(test)]
mod tests;

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, atomic::{AtomicBool, Ordering}, mpsc::Receiver},
    thread::{self, Thread},
    time::{Duration, Instant},
};

use app_system_base::events::Events;
use fuyu_relay::{Card, Decision, Desk, Endpoint, Event, Refusal, Request, drain};
use fuyu_system_base::{MESSAGE_LIMIT, Caller, Failure};
use fuyu_system_relay::{Ancestor, Asked, Gone, LONGEST_BY_PHONE, Listen, Reply, Respond, SERVICE, Shown, Told, Vouch, code, event};
use serde_json::Value;

pub use gate::{Gate, Noted};
pub use phones::{Kept, Paired, Phones, Roles, Shipped};
pub use service::RelayService;
use presses::Presses;
use state::{Dropped, State, agent_of};

const LARGEST_ASKED: usize = MESSAGE_LIMIT - (64 << 10);

pub struct Setup {
    pub home: PathBuf,
    pub program: PathBuf,
    pub bundled: Option<PathBuf>,
    pub patience: Duration,
    pub grace: Duration,
    pub phones: Phones,
}

#[derive(Clone)]
pub struct Relay(Arc<Inner>, Option<Arc<Workers>>);

struct Workers {
    inner: Arc<Inner>,
    threads: Mutex<Vec<thread::JoinHandle<()>>>,
}

impl Workers {
    fn shutdown(&self) {
        let mut threads = self.threads.lock().unwrap_or_else(PoisonError::into_inner);
        self.inner.stopped.store(true, Ordering::Release);
        for handle in threads.iter() {
            handle.thread().unpark();
        }
        self.inner.desk.shutdown();
        for handle in threads.drain(..) {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct Inner {
    home: PathBuf,
    desk: Desk,
    events: Arc<dyn Events>,
    gate: Arc<dyn Gate>,
    phones: Phones,
    presses: Presses,
    choosing: Mutex<()>,
    state: Mutex<State>,
    opened: Instant,
    grace: Duration,
    sweeper: OnceLock<Thread>,
    stopped: AtomicBool,
}

impl Relay {
    pub fn open(setup: Setup, events: Arc<dyn Events>, gate: Arc<dyn Gate>) -> Result<Relay, String> {
        let endpoint = Endpoint::new(&setup.home);
        if let Some(bundled) = &setup.bundled {
            let placed = program::path(&setup.home);
            if let Err(error) = program::place(bundled, &placed)
                && !placed.is_file()
            {
                return Err(format!("the relay was not put in place: {error}"));
            }
        }
        let (desk, received) = Desk::open(&endpoint, setup.patience).map_err(|error| format!("the relay pipe was not opened: {error}"))?;
        if let Err(error) = endpoint.record_program(&setup.program)
            && endpoint.program().as_ref() != Some(&setup.program)
        {
            desk.hand_back_all(Duration::ZERO);
            return Err(format!("the relay record was not written: {error}"));
        }
        let mut state = State::default();
        for request in drain(&setup.home) {
            state.keep_report(told(request, 0));
        }
        let (opened, grace) = (Instant::now(), setup.grace);
        let (choosing, state) = (Mutex::new(()), Mutex::new(state));
        let sweeper = OnceLock::new();
        let inner = Arc::new(Inner {
            home: setup.home, desk, events, gate, phones: setup.phones, presses: Presses::default(), choosing, state, opened, grace,
            sweeper, stopped: AtomicBool::default(),
        });
        let workers = Arc::new(Workers { inner: Arc::clone(&inner), threads: Mutex::default() });
        let pumping = Relay(Arc::clone(&inner), None);
        let pump = thread::Builder::new()
            .name("relay-pump".to_owned())
            .spawn(move || pumping.pump(&received))
            .map_err(|error| error.to_string())?;
        workers.threads.lock().unwrap_or_else(PoisonError::into_inner).push(pump);
        let sweeping = Relay(Arc::clone(&inner), None);
        let sweeper = thread::Builder::new()
            .name("relay-unclaimed".to_owned())
            .spawn(move || loop {
                if sweeping.0.stopped.load(Ordering::Acquire) {
                    return;
                }
                let due = sweeping.state().unclaimed_due(sweeping.0.grace);
                match due {
                    Some(at) => thread::park_timeout(at.saturating_duration_since(Instant::now())),
                    None => thread::park(),
                }
                if !sweeping.0.stopped.load(Ordering::Acquire) {
                    sweeping.drop_unclaimed();
                }
            })
            .map_err(|error| error.to_string())?;
        let _ = inner.sweeper.set(sweeper.thread().clone());
        sweeper.thread().unpark();
        workers.threads.lock().unwrap_or_else(PoisonError::into_inner).push(sweeper);
        Ok(Relay(inner, Some(workers)))
    }

    pub fn hand_back_all(&self, within: Duration) {
        self.0.desk.hand_back_all(within);
    }

    pub fn shutdown(&self) {
        if let Some(workers) = &self.1 {
            workers.shutdown();
        }
    }

    pub fn release(&self, owner: &str) {
        self.0.phones.stopped(owner);
        let dropped = self.state().release(owner);
        for held in dropped {
            self.let_go(&held);
        }
    }

    pub fn listen(&self, owner: &str, listen: Listen) -> Result<(), Failure> {
        let choosing = self.choosing();
        let new = self.state().want(owner, &listen);
        let named = self.name(&listen.agent);
        self.settle();
        drop(choosing);
        let (agent, channels) = (listen.agent, listen.channels);
        if named.as_deref() != Some(owner) {
            if new {
                self.0.gate.note(owner, &Noted::TakeRefused { agent, channels });
            }
            return Err(Failure::new(code::TAKEN, "another plugin takes these hooks"));
        }
        if new {
            self.0.gate.note(owner, &Noted::Took { agent, channels });
        }
        self.flush(owner);
        Ok(())
    }

    pub fn rechoose(&self) {
        let choosing = self.choosing();
        let agents = self.state().agents();
        let takers: BTreeSet<String> = agents.iter().filter_map(|agent| self.name(agent)).collect();
        self.settle();
        drop(choosing);
        takers.iter().for_each(|taker| self.flush(taker));
    }

    pub fn holds(&self, vouch: Vouch) -> bool {
        self.0.gate.taker(&vouch.agent).is_some_and(|taker| taker == vouch.plugin)
    }

    pub fn vouch(&self, caller: &str, vouch: Vouch) -> bool {
        let may = self.0.gate.taker(&vouch.agent).is_none_or(|taker| taker == vouch.plugin);
        if !may {
            let Vouch { agent, plugin, .. } = vouch;
            self.0.gate.note(caller, &Noted::ReportRefused { agent, plugin });
        }
        may
    }

    fn name(&self, agent: &str) -> Option<String> {
        let named = self.0.gate.taker(agent);
        self.state().name(agent, named.clone());
        named
    }

    fn settle(&self) {
        let moves = self.state().settle(Instant::now());
        for (owner, id) in moves.gone {
            self.0.phones.moved(&id);
            self.emit(&owner, event::GONE, &Gone::new(id));
        }
        for (owner, asked) in moves.asked {
            self.emit(&owner, event::ASKED, &asked);
        }
        for dropped in moves.dropped {
            self.let_go(&dropped);
        }
        self.wake_sweeper();
    }

    pub fn pending(&self, owner: &str) -> Vec<Asked> {
        self.state().owned(owner)
    }

    pub fn number(&self, caller: &Caller, shown: Shown) -> Result<u64, Failure> {
        self.0.phones.check_number_caller(caller)?;
        let id = shown.id.clone();
        if self.state().waiting(&id, &shown.digest).is_none() {
            return Err(Failure::new(code::UNKNOWN, "nothing of this id is waiting"));
        }
        let number = self.0.phones.number(caller, &shown)?;
        let state = self.state();
        if state.waiting(&id, &shown.digest).is_none() {
            let gone = !state.has_id(&id);
            drop(state);
            if gone {
                self.0.phones.over(&id);
            } else {
                self.0.phones.drop_shown(&shown);
            }
            return Err(Failure::new(code::UNKNOWN, "nothing of this id is waiting"));
        }
        Ok(number)
    }

    pub fn by_phone(&self, caller: &Caller, shown: &Shown) -> Result<String, Failure> {
        let waiting = self.state().waiting(&shown.id, &shown.digest).map(|asked| (asked.channel.clone(), agent_of(&asked.args), asked.body.len()));
        let Some((channel, agent, length)) = waiting else {
            return Err(Failure::new(code::UNKNOWN, "nothing of this id is waiting"));
        };
        let passed = self.0.phones.pass(caller, shown);
        let refused = match &passed {
            Ok(phone) if length > LONGEST_BY_PHONE => {
                self.0.phones.moved(&shown.id);
                Some((Some(phone), Failure::new(code::TOO_LONG, "this is answered at the computer")))
            }
            Ok(phone) if !self.0.gate.taker(&agent).is_some_and(|holder| self.0.phones.is_shipped(&holder)) => {
                self.0.phones.moved(&shown.id);
                Some((Some(phone), Failure::new(code::NOT_SHIPPED, "请求审批的插件未通过官方市场验证 / The requesting plugin is not verified by the official market")))
            }
            Ok(_) => None,
            Err((phone, why)) => Some((phone.as_ref(), phones::not_allowed(why))),
        };
        if let Some((phone, failure)) = refused {
            let whose = if self.0.phones.is_phone(caller) { self.0.phones.remote() } else { caller.plugin().unwrap_or_default() };
            self.0.gate.note(whose, &Noted::PhoneRefused { channel, agent, phone: phone.map(Paired::shown) });
            return Err(failure);
        }
        Ok(passed.map(|phone| self.0.phones.called(&phone)).unwrap_or_default())
    }

    pub fn by_press(&self, caller: &Caller, shown: Shown) -> Result<(), Failure> {
        let agent = self.state().waiting(&shown.id, &shown.digest).map(|asked| agent_of(&asked.args));
        let Some(holder) = agent.and_then(|agent| self.0.gate.taker(&agent)) else {
            return Err(Failure::new(code::UNKNOWN, "nothing of this id is waiting"));
        };
        let head = caller.plugin().unwrap_or_default();
        let is_head = caller.path.len() == 1 && self.0.gate.head(&holder).as_deref() == Some(head);
        if !is_head || !caller.click.as_ref().is_some_and(|click| click.take(&shown.seal())) {
            return Err(Failure::new(code::NOT_USER, "only a press on a button of the plugin this one is part of"));
        }
        self.0.presses.keep(shown, holder);
        Ok(())
    }

    fn redeem(&self, caller: &Caller, owner: &str, respond: &Respond) -> Option<String> {
        let shown = Shown::new(respond.id.clone(), respond.digest.clone());
        let phone = self.0.phones.redeem(caller, owner, &shown)?;
        (respond.reply == Reply::Allow).then(|| phone.shown())
    }

    pub fn respond(&self, caller: &Caller, respond: Respond) -> Result<(), Failure> {
        let owner = caller.plugin().unwrap_or_default();
        let held = self.state().of(&respond.id, owner);
        let held = held.filter(|(_, agent)| self.0.gate.taker(agent).as_deref() == Some(owner));
        let Some((channel, agent)) = held else {
            return Err(Failure::new(code::UNKNOWN, "nothing of this id is waiting"));
        };
        let allowed = respond.reply.allows();
        let direct = caller.path.len() == 1;
        let answering = if direct { &caller.path[..] } else { &caller.path[..caller.path.len() - 1] };
        let from = answering.first().map_or(owner, AsRef::as_ref);
        let proxy = self.0.gate.proxy();
        let chosen = answering.iter().all(|one| proxy.as_deref() == Some(one.as_ref()));
        let clicked = direct
            && if allowed {
                caller.click.as_ref().is_some_and(|click| click.take(&respond.seal()))
            } else {
                self.0.gate.by_user(caller)
            };
        let clicked = clicked || allowed && self.0.presses.take(&respond.id, &respond.digest, owner);
        let proxied = !matches!(respond.reply, Reply::HandBack | Reply::Silent) && !clicked;
        let phone = if allowed && proxied && !chosen { self.redeem(caller, owner, &respond) } else { None };
        if let Some(phone) = phone.clone() {
            let (channel, agent) = (channel.clone(), agent.clone());
            if self.0.gate.write_down(self.0.phones.remote(), &Noted::PhoneAllowed { channel, agent, phone }).is_err() {
                return Err(Failure::new(code::NOT_NOTED, "what the phone allowed could not be written down"));
            }
        } else if allowed && proxied && !chosen {
            self.0.gate.note(from, &Noted::ProxyRefused { channel, agent });
            return Err(Failure::new(code::NOT_USER, "only the user, or the plugin they chose, can allow"));
        }
        let given = self.give(respond);
        match (&given, phone) {
            (Ok(()), None) if proxied => self.0.gate.note(from, &Noted::Proxied { channel, agent, allowed }),
            (Err(_), Some(phone)) => self.0.gate.note(self.0.phones.remote(), &Noted::PhoneMissed { channel, agent, phone }),
            _ => {}
        }
        given
    }

    fn give(&self, respond: Respond) -> Result<(), Failure> {
        let decision = match respond.reply {
            Reply::HandBack => Decision::HandBack,
            Reply::Silent => Decision::Silent,
            Reply::Allow => Decision::Allow,
            Reply::Deny(reason) => Decision::Deny(reason),
            Reply::Answer(answer) => Decision::Answer(answer.into_bytes()),
        };
        let (code, over) = match self.0.desk.decide(&respond.id, &respond.digest, decision) {
            Ok(()) => {
                self.forget(&respond.id);
                return Ok(());
            }
            Err(Refusal::OtherContent) => (code::CHANGED, false),
            Err(Refusal::Away) => (code::AWAY, false),
            Err(Refusal::Late) => (code::LATE, true),
            Err(Refusal::Unsupported) => (code::UNSUPPORTED, false),
            Err(Refusal::Settled) => (code::SETTLED, true),
            Err(Refusal::Unknown) => (code::UNKNOWN, true),
        };
        if over {
            self.forget(&respond.id);
        }
        Err(Failure::new(code, "the answer was not given to the agent"))
    }

    fn forget(&self, id: &str) -> Option<state::Held> {
        let held = self.state().remove(id);
        self.0.phones.over(id);
        self.0.presses.over(id);
        held
    }

    pub(crate) fn flush(&self, owner: &str) {
        let _choosing = self.choosing();
        let reports = self.state().reports_for(owner);
        let mut iter = reports.into_iter();
        while let Some(report) = iter.next() {
            if !self.emit(owner, event::TOLD, &report) {
                let mut kept = vec![report];
                kept.extend(iter);
                self.state().keep_reports_front(kept);
                break;
            }
        }
    }

    pub(crate) fn home(&self) -> &std::path::Path {
        &self.0.home
    }

    fn pump(&self, received: &Receiver<Event>) {
        for event in received {
            if self.0.stopped.load(Ordering::Acquire) {
                return;
            }
            match event {
                Event::Card(card) => self.arrived(*card),
                Event::Note(request) => self.reported(told(*request, now_ms())),
                Event::Closed(id) => self.closed(&id),
            }
        }
    }

    fn arrived(&self, card: Card) {
        let unreadable = std::str::from_utf8(&card.request.body).is_err();
        if unreadable || card.request.channel == "approval" && !card.show {
            self.answer(&card.request.id, &card.digest, Decision::Silent);
            return;
        }
        let asked = asked(card);
        if serde_json::to_vec(&asked).map_or(true, |bytes| bytes.len() > LARGEST_ASKED) {
            self.answer(&asked.id, &asked.digest, Decision::Silent);
            return;
        }
        let _choosing = self.choosing();
        let named = self.name(&agent_of(&asked.args));
        if self.state().passes_over(&asked.channel, &asked.args) {
            self.answer(&asked.id, &asked.digest, Decision::Silent);
            return;
        }
        let owner = self.state().hold(asked.clone(), Instant::now());
        match owner {
            Some(owner) => {
                self.emit(&owner, event::ASKED, &asked);
            }
            None if named.is_none() && self.0.opened.elapsed() >= self.0.grace => {
                self.state().remove(&asked.id);
                self.answer(&asked.id, &asked.digest, Decision::Silent);
            }
            None => self.wake_sweeper(),
        }
    }

    fn reported(&self, told: Told) {
        let _choosing = self.choosing();
        self.name(&agent_of(&told.args));
        let owner = self.state().taker(&told.channel, &told.args);
        match owner {
            Some(owner) if self.emit(&owner, event::TOLD, &told) => {}
            _ => self.state().keep_report(told),
        }
    }

    fn closed(&self, id: &str) {
        let owner = self.forget(id).and_then(|held| held.owner);
        if let Some(owner) = owner {
            self.emit(&owner, event::GONE, &Gone::new(id.to_owned()));
        }
    }

    fn wake_sweeper(&self) {
        if let Some(sweeper) = self.0.sweeper.get() {
            sweeper.unpark();
        }
    }

    fn drop_unclaimed(&self) {
        let unclaimed = self.state().unclaimed(Instant::now(), self.0.grace);
        for dropped in unclaimed {
            self.let_go(&dropped);
        }
    }

    fn let_go(&self, dropped: &Dropped) {
        let decision = if dropped.was_given { Decision::HandBack } else { Decision::Silent };
        self.0.phones.over(&dropped.id);
        self.answer(&dropped.id, &dropped.digest, decision);
    }

    fn answer(&self, id: &str, digest: &str, decision: Decision) {
        let _ = self.0.desk.decide(id, digest, decision);
    }

    fn emit<T: serde::Serialize>(&self, owner: &str, event: &str, body: &T) -> bool {
        let body = serde_json::to_value(body).unwrap_or(Value::Null);
        self.0.events.emit(owner, SERVICE, event, body)
    }

    fn choosing(&self) -> MutexGuard<'_, ()> {
        self.0.choosing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn asked(card: Card) -> Asked {
    let Request { id, channel, args, body, cwd, env, ancestors: above, .. } = card.request;
    Asked::new()
        .with_id(id)
        .with_channel(channel)
        .with_args(args)
        .with_body(String::from_utf8_lossy(&body).into_owned())
        .with_cwd(cwd)
        .with_env(env)
        .with_ancestors(ancestors(above))
        .with_arrived_ms(card.arrived_ms)
        .with_deadline_ms(card.deadline_ms)
        .with_digest(card.digest)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

fn told(request: Request, arrived_ms: u64) -> Told {
    Told::new()
        .with_channel(request.channel)
        .with_args(request.args)
        .with_body(String::from_utf8_lossy(&request.body).into_owned())
        .with_cwd(request.cwd)
        .with_env(request.env)
        .with_ancestors(ancestors(request.ancestors))
        .with_arrived_ms(arrived_ms)
}

fn ancestors(above: Vec<fuyu_relay::Ancestor>) -> Vec<Ancestor> {
    above.into_iter().map(|one| Ancestor::new().with_pid(one.pid).with_name(one.name).with_started(one.started)).collect()
}
