use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::Instant,
};

use app_system_base::{Error, Result, clock::wall_ms, flow::Latest, subscription::Subscription};
use fuyu_system_sound::media_session::Sessions;

use super::{
    Act, Device, Hear, Pace, Players, Signal, Trouble,
    board::{Board, Stale},
    names::Names,
    retry::Retry,
    sounding::Own,
};

const MOST_THREADS: usize = 4;

type Job = Box<dyn FnOnce(&mut Desk) + Send>;

enum Message {
    Wake,
    Call(Job),
}

enum Leaving {
    Gone,
    Stays,
    Heard(Message),
}

#[derive(Default)]
struct Shift {
    worker: Option<(u64, Sender<Message>)>,
    last: u64,
    listeners: BTreeMap<u64, Arc<Latest<Sessions>>>,
    next_listener: u64,
    newcomer: bool,
    shown: Option<Sessions>,
    names: Names,
}

pub(super) struct Crew {
    device: Arc<dyn Device>,
    pace: Pace,
    own: Own,
    shift: Mutex<Shift>,
    versions: AtomicU32,
    threads: AtomicUsize,
}

impl Crew {
    pub(super) fn new(device: Arc<dyn Device>, pace: Pace, own: Own) -> Arc<Self> {
        Arc::new(Self {
            device,
            pace,
            own,
            shift: Mutex::default(),
            versions: AtomicU32::new(0),
            threads: AtomicUsize::new(0),
        })
    }

    pub(super) fn is_working(&self) -> bool {
        self.threads.load(Ordering::SeqCst) > 0
    }

    pub(super) fn shown(&self) -> Option<Sessions> {
        self.shift().shown.clone()
    }

    pub(super) fn listen(self: &Arc<Self>, latest: Arc<Latest<Sessions>>) -> Subscription {
        let (id, posted) = {
            let mut shift = self.shift();
            shift.next_listener += 1;
            let id = shift.next_listener;
            shift.listeners.insert(id, Arc::clone(&latest));
            shift.newcomer = true;
            (id, self.post(&mut shift, Message::Wake))
        };
        if posted.is_err() {
            latest.publish(Sessions::default());
        }
        let crew = Arc::clone(self);
        Subscription::new(move || {
            let mut shift = crew.shift();
            let left = shift.listeners.remove(&id);
            if let Some((_, worker)) = &shift.worker {
                let _ = worker.send(Message::Wake);
            }
            drop(shift);
            drop(left);
        })
    }

    pub(super) fn call<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&mut Desk) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let given_up = Arc::new(AtomicBool::new(false));
        let theirs = Arc::clone(&given_up);
        let (give, take) = mpsc::channel();
        let job: Job = Box::new(move |desk| {
            if !theirs.load(Ordering::SeqCst) {
                let _ = give.send(work(desk));
            }
        });
        let worker = self.post(&mut self.shift(), Message::Call(job))?;
        match take.recv_timeout(self.pace.call) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                given_up.store(true, Ordering::SeqCst);
                self.replace(worker);
                Err(Error::timeout("the players did not answer"))
            }
            Err(RecvTimeoutError::Disconnected) => {
                Err(Error::failed("the players could not be asked"))
            }
        }
    }

    fn post(self: &Arc<Self>, shift: &mut Shift, message: Message) -> Result<u64> {
        let message = match &shift.worker {
            Some((number, worker)) => match worker.send(message) {
                Ok(()) => return Ok(*number),
                Err(unsent) => unsent.0,
            },
            None => message,
        };
        let (number, worker) = self.start(shift)?;
        worker
            .send(message)
            .map_err(|_| Error::failed("the players could not be asked"))?;
        Ok(number)
    }

    fn start(self: &Arc<Self>, shift: &mut Shift) -> Result<(u64, Sender<Message>)> {
        shift.worker = None;
        shift.shown = None;
        if self.threads.load(Ordering::SeqCst) >= MOST_THREADS {
            return Err(Error::busy("the players do not answer"));
        }
        shift.last += 1;
        let number = shift.last;
        let (sender, messages) = mpsc::channel();
        let crew = Arc::clone(self);
        let board = Board::new(self.own.clone(), shift.names.clone());
        let to_self = sender.clone();
        self.threads.fetch_add(1, Ordering::SeqCst);
        let started = thread::Builder::new()
            .name("fuyu-media".into())
            .spawn(move || {
                Desk::new(Arc::clone(&crew), number, board, to_self).run(&messages);
                crew.finished();
            });
        if let Err(error) = started {
            self.threads.fetch_sub(1, Ordering::SeqCst);
            return Err(Error::failed(error.to_string()));
        }
        shift.worker = Some((number, sender.clone()));
        Ok((number, sender))
    }

    fn replace(self: &Arc<Self>, number: u64) {
        let mut shift = self.shift();
        if !is_on(&shift, number) {
            return;
        }
        shift.worker = None;
        shift.shown = None;
        for listener in shift.listeners.values() {
            listener.publish(Sessions::default());
        }
        if !shift.listeners.is_empty() {
            let _ = self.post(&mut shift, Message::Wake);
        }
    }

    fn finished(self: &Arc<Self>) {
        self.threads.fetch_sub(1, Ordering::SeqCst);
        let mut shift = self.shift();
        if shift.worker.is_none() && !shift.listeners.is_empty() {
            let _ = self.post(&mut shift, Message::Wake);
        }
    }

    fn shift(&self) -> MutexGuard<'_, Shift> {
        self.shift.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn is_on(shift: &Shift, number: u64) -> bool {
    shift.worker.as_ref().is_some_and(|(on, _)| *on == number)
}

pub(super) struct Desk {
    crew: Arc<Crew>,
    number: u64,
    to_self: Sender<Message>,
    players: Option<Box<dyn Players>>,
    heard: Arc<Mutex<Stale>>,
    board: Board,
    retry: Retry,
    due: Option<Instant>,
    check: Instant,
    called: Option<Instant>,
}

impl Desk {
    fn new(crew: Arc<Crew>, number: u64, board: Board, to_self: Sender<Message>) -> Self {
        let retry = Retry::new(&crew.pace);
        Self {
            crew,
            number,
            to_self,
            players: None,
            heard: Arc::default(),
            board,
            retry,
            due: None,
            check: Instant::now(),
            called: None,
        }
    }

    fn run(&mut self, messages: &Receiver<Message>) {
        loop {
            if !self.still_on() {
                return;
            }
            self.guarded(Self::step);
            let next = match self.wait() {
                Some(until) => {
                    messages.recv_timeout(until.saturating_duration_since(Instant::now()))
                }
                None => match self.leave(messages) {
                    Leaving::Gone => return,
                    Leaving::Stays => continue,
                    Leaving::Heard(message) => Ok(message),
                },
            };
            match next {
                Ok(Message::Call(job)) => {
                    if !self.still_on() {
                        return;
                    }
                    self.guarded(|desk| job(desk));
                    self.called = Some(Instant::now());
                }
                Ok(Message::Wake) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn guarded(&mut self, work: impl FnOnce(&mut Self)) {
        if catch_unwind(AssertUnwindSafe(|| work(self))).is_err() {
            self.lost();
        }
    }

    fn still_on(&self) -> bool {
        is_on(&self.crew.shift(), self.number)
    }

    fn listened(&self) -> bool {
        !self.crew.shift().listeners.is_empty()
    }

    fn leave(&self, messages: &Receiver<Message>) -> Leaving {
        let mut shift = self.crew.shift();
        if !is_on(&shift, self.number) {
            return Leaving::Gone;
        }
        if !shift.listeners.is_empty() {
            return Leaving::Stays;
        }
        if let Ok(message) = messages.try_recv() {
            return Leaving::Heard(message);
        }
        shift.worker = None;
        shift.shown = None;
        Leaving::Gone
    }

    fn wait(&self) -> Option<Instant> {
        let lingers = self.called.map(|called| called + self.crew.pace.linger);
        if !self.listened() && lingers.is_none_or(|until| Instant::now() >= until) {
            return None;
        }
        let next = if self.players.is_some() {
            self.due.map_or(self.check, |due| due.min(self.check))
        } else {
            self.retry.at().unwrap_or_else(Instant::now)
        };
        match lingers {
            Some(until) if !self.listened() => Some(until.min(next.max(Instant::now()))),
            _ => Some(next),
        }
    }

    fn step(&mut self) {
        self.greet();
        let now = Instant::now();
        if self.players.is_none() {
            if self.retry.ready(now) {
                self.connect();
            }
            return;
        }
        let (lost, waiting) = {
            let heard = self.heard();
            (heard.lost, !heard.is_empty())
        };
        if lost {
            self.lost();
            return;
        }
        if waiting && self.due.is_none() {
            self.due = Some(now + self.crew.pace.coalesce);
        }
        if self.due.is_some_and(|due| now >= due) {
            self.due = None;
            let stale = std::mem::take(&mut *self.heard());
            self.refresh(&stale);
        } else if now >= self.check {
            let silent = self.players.as_ref().is_some_and(|all| all.silent());
            self.refresh(&if silent {
                Stale::everything()
            } else {
                Stale::sessions()
            });
        }
    }

    fn connect(&mut self) -> bool {
        self.due = None;
        self.heard = Arc::default();
        let (heard, wake) = (Arc::clone(&self.heard), self.to_self.clone());
        let hear: Hear = Arc::new(move |signal: Signal| {
            let first = {
                let mut heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
                let first = heard.is_empty();
                heard.add(signal);
                first || heard.lost
            };
            if first {
                let _ = wake.send(Message::Wake);
            }
        });
        match self.crew.device.open(hear) {
            Ok(players) => self.players = Some(players),
            Err(_) => {
                self.lost();
                return false;
            }
        }
        let connected = self.refresh(&Stale::everything());
        if connected {
            self.retry.connected(Instant::now());
        }
        connected
    }

    fn lost(&mut self) {
        let players = self.players.take();
        let _ = catch_unwind(AssertUnwindSafe(|| drop(players)));
        self.due = None;
        self.heard = Arc::default();
        self.retry.failed(Instant::now());
        self.publish(&Sessions::default());
    }

    fn refresh(&mut self, stale: &Stale) -> bool {
        let Some(players) = self.players.as_mut() else {
            return false;
        };
        let versions = &self.crew.versions;
        let next = || {
            versions
                .fetch_add(1, Ordering::SeqCst)
                .wrapping_add(1)
                .max(1)
        };
        let read = self.board.refresh(players.as_mut(), stale, wall_ms(), next);
        self.check = Instant::now() + self.crew.pace.check;
        if read.is_err() {
            self.lost();
            return false;
        }
        let sessions = self.board.sessions();
        self.publish(&sessions);
        true
    }

    fn publish(&self, sessions: &Sessions) {
        let listeners: Vec<_> = {
            let mut shift = self.crew.shift();
            if !is_on(&shift, self.number) {
                return;
            }
            shift.shown = Some(sessions.clone());
            shift.names = self.board.names().clone();
            shift.newcomer = false;
            shift.listeners.values().cloned().collect()
        };
        for listener in listeners {
            listener.publish(sessions.clone());
        }
    }

    fn greet(&self) {
        let shown = {
            let shift = self.crew.shift();
            shift.shown.clone().filter(|_| shift.newcomer)
        };
        if let Some(shown) = shown {
            self.publish(&shown);
        }
    }

    fn heard(&self) -> MutexGuard<'_, Stale> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn reach(&mut self) -> bool {
        self.players.is_some() || (self.retry.ready(Instant::now()) && self.connect())
    }

    pub(super) fn sessions(&mut self) -> Sessions {
        if self.reach() {
            self.board.sessions()
        } else {
            Sessions::default()
        }
    }

    fn find(&mut self, id: &str) -> Result<u64> {
        if !self.reach() || !self.refresh(&Stale::sessions()) {
            return Err(Error::unreachable("the players could not be asked"));
        }
        self.board
            .key(id)
            .ok_or_else(|| Error::not_found("the player is gone"))
    }

    fn ask<T>(
        &mut self,
        ask: impl FnOnce(&mut dyn Players) -> std::result::Result<T, Trouble>,
    ) -> Result<T> {
        let players = self
            .players
            .as_mut()
            .ok_or_else(|| Error::unreachable("the players could not be asked"))?;
        match ask(players.as_mut()) {
            Ok(answer) => Ok(answer),
            Err(Trouble::Refused(error)) => Err(error),
            Err(Trouble::Lost(message)) => {
                self.lost();
                Err(Error::unreachable(message))
            }
        }
    }

    pub(super) fn act(&mut self, id: &str, act: Act) -> Result<()> {
        let key = self.find(id)?;
        let can = self.ask(|players| players.playing(key))?.can;
        let act = match act {
            Act::Seek(to) => Act::Seek(self.within(id, to)),
            other => other,
        };
        let takes = match act {
            Act::PlayPause => can.play_pause,
            Act::Next => can.next,
            Act::Previous => can.previous,
            Act::Seek(_) => can.seek,
            Act::Shuffle(_) => can.shuffle,
            Act::Repeat(_) => can.repeat,
        };
        if !self.still_on() {
            return Err(Error::timeout("the players did not answer"));
        }
        if takes && self.ask(|players| players.act(key, act))? {
            Ok(())
        } else {
            Err(Error::unsupported("the player does not take this button"))
        }
    }

    fn within(&self, id: &str, to: u64) -> u64 {
        self.board
            .session(id)
            .and_then(|session| session.timeline)
            .map(|timeline| timeline.duration_ms)
            .filter(|duration| *duration > 0)
            .map_or(to, |duration| to.min(duration))
    }

    pub(super) fn picture(&mut self, id: &str) -> Result<Option<Vec<u8>>> {
        let key = self.find(id)?;
        self.ask(|players| players.picture(key))
    }
}
