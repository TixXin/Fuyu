mod board;
mod budget;
mod capture;
mod content;
mod keeper;
mod kept;
mod loan;
mod marks;
mod payload;
mod pending;
mod picture;
mod save;
mod service;
mod write;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{System, Turn, take_turn};

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    blob::Blobs,
    clock::Clock,
    contract::Out,
    flow::{Flow, hold},
    poll::Poller,
    subscription::Subscription,
    trace::{Tracer, What, record},
};
use fuyu_system_input::clipboard::{
    Borrow, Borrowed, Change, Content, Current, Data, Formats, KEEP_BYTES, KEEP_CHANGES, Kind,
    LOAN_MS, MAX_LOAN_MS, Owner, Read, Watch, Write,
};

pub use board::{Access, Changed, Dialect, Items, Pasteboard, Session};
pub use loan::{Aside, Loan};
pub use service::ClipboardService;

use self::{
    budget::{Budget, Charge},
    capture::{Poke, look},
    content::Want,
    keeper::{Job, hand_over, png_of},
    kept::{Entry, Kept, Stamp, State},
    loan::Loaned,
};

const EXPIRY_CHECK: Duration = Duration::from_secs(10);
const BORROWED: &str = "borrowed it";
const READ_PRIVATE: &str = "read content marked not to be recorded";

pub struct Gate {
    last: u64,
    last_seen: u64,
    last_write: Option<(u64, String)>,
    loan: Option<Loaned>,
    loans: u64,
    keeper: Option<mpsc::SyncSender<Job>>,
    waiting: Option<Job>,
    closed: bool,
}

impl Gate {
    fn flush(&mut self) -> Result<bool> {
        let Some(job) = self.waiting.take() else {
            return Ok(true);
        };
        let gone = || Error::gone("the clipboard listener stopped");
        match self.keeper.as_ref().ok_or_else(gone)?.try_send(job) {
            Ok(()) => Ok(true),
            Err(mpsc::TrySendError::Full(job)) => {
                self.waiting = Some(job);
                Ok(false)
            }
            Err(mpsc::TrySendError::Disconnected(_)) => Err(gone()),
        }
    }

    fn writer_of(&self, version: u64) -> Option<String> {
        self.last_write
            .as_ref()
            .filter(|(written, _)| *written == version)
            .map(|(_, writer)| writer.clone())
    }
}

#[derive(Default)]
struct Expiry {
    armed: bool,
    task: Option<Subscription>,
}

pub struct Shared {
    board: Arc<dyn Pasteboard>,
    blobs: Blobs,
    clock: Arc<dyn Clock>,
    trace: Tracer,
    poller: Poller,
    pending: pending::Budget,
    kept: Mutex<Kept>,
    gate: Mutex<Gate>,
    expiry: Mutex<Expiry>,
    quiet_until: Mutex<Option<Instant>>,
    me: Weak<Shared>,
}

impl Shared {
    fn is_quiet(&self) -> bool {
        lock(&self.quiet_until).is_some_and(|until| Instant::now() < until)
    }

    fn expire_later(&self) {
        let mut expiry = lock(&self.expiry);
        if expiry.armed || lock(&self.kept).is_empty() {
            return;
        }
        expiry.armed = true;
        let me = self.me.clone();
        expiry.task = Some(self.poller.add(EXPIRY_CHECK, move || {
            let shared = me.upgrade()?;
            let mut expiry = lock(&shared.expiry);
            let mut kept = lock(&shared.kept);
            kept.purge(shared.clock.wall_ms());
            expiry.armed = !kept.is_empty();
            expiry.armed.then_some(EXPIRY_CHECK)
        }));
    }
}

struct Running {
    watching: Subscription,
    pokes: mpsc::SyncSender<Poke>,
    reader: thread::JoinHandle<()>,
    keeper: thread::JoinHandle<()>,
}

#[derive(Default)]
struct Listening {
    holders: usize,
    running: Option<Running>,
}

struct Lent {
    owner: String,
    loan: Loan,
    _timer: Subscription,
    _charge: Charge,
}

struct Inner {
    shared: Arc<Shared>,
    listening: Mutex<Listening>,
    lent: Mutex<HashMap<u64, Lent>>,
    budget: Arc<Budget>,
    next: AtomicU64,
}

#[derive(Clone)]
pub struct Clipboard {
    inner: Arc<Inner>,
}

impl Clipboard {
    pub fn new(
        board: Arc<dyn Pasteboard>,
        folder: PathBuf,
        blobs: Blobs,
        clock: Arc<dyn Clock>,
        poller: Poller,
        trace: Tracer,
    ) -> Self {
        let now = clock.wall_ms();
        let kept = Kept::load(folder, now);
        let mut last = kept.state().last.max(kept.last());
        if last == 0 {
            last = u64::try_from(now).unwrap_or(0);
        }
        let gate = Gate {
            last,
            last_seen: 0,
            last_write: None,
            loan: None,
            loans: 0,
            keeper: None,
            waiting: None,
            closed: false,
        };
        let shared = Arc::new_cyclic(|me| Shared {
            board,
            blobs,
            clock,
            trace,
            poller,
            pending: pending::Budget::new(KEEP_BYTES),
            kept: Mutex::new(kept),
            gate: Mutex::new(gate),
            expiry: Mutex::default(),
            quiet_until: Mutex::default(),
            me: me.clone(),
        });
        shared.expire_later();
        let inner = Inner {
            shared,
            listening: Mutex::default(),
            lent: Mutex::default(),
            budget: Arc::default(),
            next: AtomicU64::new(1),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn hush(&self, duration: Duration) {
        let until = Instant::now() + duration;
        let mut quiet = lock(&self.inner.shared.quiet_until);
        *quiet = (*quiet).max(Some(until));
    }

    pub fn keep_listening(&self) -> Result<Subscription> {
        let mut listening = lock(&self.inner.listening);
        if lock(&self.inner.shared.gate).closed {
            return Err(Error::failed("the clipboard is closed"));
        }
        if listening.running.is_none() {
            listening.running = Some(start(&self.inner.shared)?);
        }
        listening.holders += 1;
        let inner = Arc::clone(&self.inner);
        Ok(Subscription::new(move || {
            let mut listening = lock(&inner.listening);
            listening.holders -= 1;
            if listening.holders == 0
                && let Some(running) = listening.running.take()
            {
                stop(&inner.shared, running);
            }
        }))
    }

    pub fn watch(&self, owner: &str, watch: Watch, out: Out<Change>) -> Flow {
        let clipboard = self.clone();
        let owner = owner.to_owned();
        hold(move || {
            let held = clipboard.keep_listening()?;
            let id = clipboard.inner.next.fetch_add(1, Ordering::SeqCst);
            let keeper = lock(&clipboard.inner.shared.gate)
                .keeper
                .clone()
                .ok_or_else(|| Error::failed("the clipboard is not being listened to"))?;
            let live = Arc::new(());
            let join = Job::Join {
                id,
                owner,
                after: watch.after,
                out,
                live: Arc::downgrade(&live),
            };
            keeper.try_send(join).map_err(|error| match error {
                mpsc::TrySendError::Full(_) => Error::busy("the clipboard queue is full"),
                mpsc::TrySendError::Disconnected(_) => Error::gone("the clipboard listener stopped"),
            })?;
            Ok(Subscription::new(move || {
                drop(live);
                let _ = keeper.try_send(Job::Leave(id));
                drop(keeper);
                drop(held);
            }))
        })
    }

    pub fn read(&self, owner: &str, request: &Read) -> Result<Current> {
        if let Some(seq) = request.seq {
            return self.read_kept(owner, seq, &request.kinds);
        }
        let shared = &self.inner.shared;
        let want = Want::Only {
            kinds: &request.kinds,
            include_private: request.include_private,
        };
        let seen = look(shared, want)?;
        if seen.private && request.include_private && !owner.is_empty() {
            record(&shared.trace, owner, What::Clipboard, READ_PRIVATE);
        }
        let written_by = lock(&shared.gate).writer_of(seen.version);
        let entry = Entry {
            stamp: Stamp::default(),
            private: seen.private,
            text: seen.held.text,
            html: seen.held.html,
            png: seen.held.picture.and_then(png_of),
            files: seen.held.files,
        };
        Ok(Current::new()
            .with_kinds(seen.kinds)
            .with_private(seen.private)
            .with_remote(seen.remote)
            .with_written_by(written_by)
            .with_program(seen.program)
            .with_content(content_of(shared, owner, &entry)?))
    }

    fn read_kept(&self, owner: &str, seq: u64, kinds: &[Kind]) -> Result<Current> {
        let shared = &self.inner.shared;
        let found = {
            let mut kept = lock(&shared.kept);
            kept.purge(shared.clock.wall_ms());
            kept.get(seq)
        };
        let entry = found
            .and_then(|slot| slot.entry())
            .ok_or_else(|| Error::not_found("that change is no longer kept"))?;
        let wants = |kind| kinds.is_empty() || kinds.contains(&kind);
        let chosen = Entry {
            stamp: entry.stamp,
            private: entry.private,
            text: entry.text.filter(|_| wants(Kind::Text)),
            html: entry.html.filter(|_| wants(Kind::Html)),
            png: entry.png.filter(|_| wants(Kind::Image)),
            files: if wants(Kind::Files) {
                entry.files
            } else {
                Vec::new()
            },
        };
        Ok(Current::new()
            .with_kinds(chosen.stamp.kinds.clone())
            .with_private(chosen.private)
            .with_remote(chosen.stamp.remote)
            .with_written_by(chosen.stamp.written_by.clone())
            .with_program(chosen.stamp.program.clone())
            .with_content(content_of(shared, owner, &chosen)?))
    }

    pub fn write(&self, writer: &str, request: Write) -> Result<()> {
        write::write(&self.inner.shared, writer, request)
    }

    pub fn formats(&self) -> Result<Formats> {
        let seen = look(&self.inner.shared, Want::Nothing)?;
        Ok(Formats::new().with_kinds(seen.kinds).with_names(seen.names).with_private(seen.private))
    }

    pub fn owner(&self) -> Result<Owner> {
        let seen = look(&self.inner.shared, Want::Nothing)?;
        Ok(Owner::new()
            .with_written_by(lock(&self.inner.shared.gate).writer_of(seen.version))
            .with_program(seen.program))
    }

    pub fn borrow(&self, owner: &str) -> Result<Loan> {
        loan::borrow(&self.inner.shared, owner)
    }

    pub fn set_aside(&self) -> Result<Aside> {
        loan::set_aside(&self.inner.shared)
    }

    pub fn lend(&self, owner: &str, request: Borrow) -> Result<Borrowed> {
        let shared = &self.inner.shared;
        let mut limit = request.limit_ms.unwrap_or(LOAN_MS).clamp(1, MAX_LOAN_MS);
        let mut lent = lock(&self.inner.lent);
        if !owner.is_empty() {
            let left = self.inner.budget.left(owner, shared.clock.steady_ms());
            if left == 0 {
                return Err(Error::busy(
                    "this plugin has held the clipboard long enough for now",
                ));
            }
            limit = limit.min(left);
        }
        let loan = self.borrow(owner)?;
        if !owner.is_empty() {
            record(&shared.trace, owner, What::Clipboard, BORROWED);
        }
        let budget = Arc::clone(&self.inner.budget);
        let charge = Charge::start(budget, Arc::clone(&shared.clock), owner);
        let number = self.inner.next.fetch_add(1, Ordering::SeqCst);
        let inner = Arc::downgrade(&self.inner);
        let timer = self
            .inner
            .shared
            .poller
            .add(Duration::from_millis(limit.into()), move || {
                let late = lock(&inner.upgrade()?.lent).remove(&number);
                drop(late);
                None
            });
        let entry = Lent {
            owner: owner.to_owned(),
            loan,
            _timer: timer,
            _charge: charge,
        };
        lent.insert(number, entry);
        Ok(Borrowed::new(number, limit))
    }

    pub fn give_back(&self, owner: &str, loan: u64) -> Result<()> {
        let held = {
            let mut lent = lock(&self.inner.lent);
            match lent.get(&loan) {
                Some(held) if held.owner == owner => lent.remove(&loan),
                _ => None,
            }
        };
        let held = held.ok_or_else(|| Error::not_found("there is no such loan"))?;
        held.loan.give_back()
    }

    pub fn release(&self, owner: &str) {
        let gone: Vec<Lent> = {
            let mut lent = lock(&self.inner.lent);
            let ids: Vec<u64> = lent
                .iter()
                .filter(|(_, held)| held.owner == owner)
                .map(|(id, _)| *id)
                .collect();
            ids.iter().filter_map(|id| lent.remove(id)).collect()
        };
        drop(gone);
    }

    pub fn close(&self) {
        let shared = &self.inner.shared;
        lock(&shared.gate).closed = true;
        let lent = std::mem::take(&mut *lock(&self.inner.lent));
        drop(lent);
        let running = lock(&self.inner.listening).running.take();
        if let Some(running) = running {
            stop(shared, running);
        }
        let expiry = lock(&shared.expiry).task.take();
        drop(expiry);
        lock(&shared.kept).clear();
        remember(shared, false);
    }

    #[cfg(test)]
    fn settle(&self) {
        let (done, wait) = mpsc::channel();
        {
            let listening = lock(&self.inner.listening);
            let Some(running) = &listening.running else {
                return;
            };
            let _ = running.pokes.send(Poke::Sync(done));
        }
        wait.recv_timeout(Duration::from_secs(60))
            .expect("the clipboard threads answer");
    }
}

fn content_of(shared: &Shared, owner: &str, entry: &Entry) -> Result<Content> {
    let (content, missing) = hand_over(shared, owner, entry);
    let Some((_, error)) = missing.into_iter().next() else {
        return Ok(content);
    };
    for data in [content.text, content.html, content.image] {
        if let Some(Data::Blob(blob)) = data {
            shared.blobs.remove(owner, blob);
        }
    }
    Err(error)
}

fn start(shared: &Arc<Shared>) -> Result<Running> {
    let spawn = |name: &str, work: Box<dyn FnOnce() + Send>| {
        thread::Builder::new()
            .name(name.into())
            .spawn(work)
            .map_err(|error| Error::failed(error.to_string()))
    };
    let (jobs, queue) = mpsc::sync_channel(KEEP_CHANGES);
    let (pokes, asked) = mpsc::sync_channel(1);
    let theirs = Arc::clone(shared);
    let keeper = spawn(
        "fuyu-clipboard-keep",
        Box::new(move || keeper::run(&theirs, queue)),
    )?;
    let theirs = Arc::clone(shared);
    let reader = spawn(
        "fuyu-clipboard",
        Box::new(move || capture::run(&theirs, asked)),
    )?;
    let state = lock(&shared.kept).state();
    let catching_up = {
        let mut gate = lock(&shared.gate);
        let current = shared.board.version();
        let catching_up = state.listening && state.version != current;
        gate.last_seen = if catching_up { state.version } else { current };
        gate.keeper = Some(jobs);
        catching_up
    };
    let changed = pokes.clone();
    let watching = shared.board.watch(Arc::new(move || {
        let _ = changed.try_send(Poke::Changed);
    }));
    let watching = match watching {
        Ok(watching) => watching,
        Err(error) => {
            {
                let mut gate = lock(&shared.gate);
                gate.keeper = None;
                gate.waiting = None;
            }
            let _ = pokes.send(Poke::Stop);
            let _ = reader.join();
            let _ = keeper.join();
            return Err(error);
        }
    };
    remember(shared, true);
    let _ = pokes.send(if catching_up {
        Poke::CatchUp
    } else {
        Poke::Changed
    });
    Ok(Running {
        watching,
        pokes,
        reader,
        keeper,
    })
}

fn stop(shared: &Shared, running: Running) {
    let Running {
        watching,
        pokes,
        reader,
        keeper,
    } = running;
    drop(watching);
    let _ = pokes.send(Poke::Stop);
    let own = thread::current().id();
    if reader.thread().id() != own {
        let _ = reader.join();
    }
    let (keeping, waiting) = {
        let mut gate = lock(&shared.gate);
        (gate.keeper.take(), gate.waiting.take())
    };
    if let Some(keeping) = keeping {
        if keeper.thread().id() == own {
            let _ = keeping.try_send(Job::Stop);
        } else {
            if let Some(job) = waiting {
                let _ = keeping.send(job);
            }
            let _ = keeping.send(Job::Stop);
        }
    }
    if keeper.thread().id() != own {
        let _ = keeper.join();
        remember(shared, false);
    }
}

fn remember(shared: &Shared, listening: bool) {
    let (last, version) = {
        let gate = lock(&shared.gate);
        (gate.last, gate.last_seen)
    };
    let _ = lock(&shared.kept).remember(State {
        last,
        version,
        listening,
    });
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(all(test, windows))]
#[path = "station/win.rs"]
mod station;
#[cfg(test)]
mod tests;
