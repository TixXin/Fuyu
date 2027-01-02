#[cfg(target_os = "macos")]
mod mac;
pub(crate) mod text;
#[cfg(windows)]
mod win;

#[cfg(test)]
mod tests;

use std::{
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use text::{PreparedToast, TagTable, prepare, tag_of};

pub fn shows_words_when_locked(id: &str) -> bool {
    #[cfg(windows)]
    return win::shows_words_when_locked(id);
    #[cfg(target_os = "macos")]
    {
        let _ = id;
        mac::shows_words_when_locked()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastPermission {
    Granted,
    Refused,
    NotAsked,
    Unknown,
    NotNeeded,
}

pub fn toast_permission() -> ToastPermission {
    #[cfg(target_os = "macos")]
    return mac::permission();
    #[cfg(not(target_os = "macos"))]
    ToastPermission::NotNeeded
}

const DROP_PATIENCE: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastIdentity {
    pub id: String,
    pub name: String,
    pub icon: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: String,
    pub title: String,
    pub body: String,
    pub buttons: Vec<ToastButton>,
    pub silent: bool,
    pub passive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastButton {
    pub action: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastTold {
    Pressed { id: String, action: Option<String> },
    Shown { id: String },
    Refused { id: String },
    NeverShown { id: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BackendEvent {
    Pressed { tag: String, turn: u64, action: Option<String> },
    Shown { tag: String, turn: u64 },
    Refused { tag: String, turn: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Shown,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Waiting,
    Refused,
}

impl Answer {
    pub(crate) fn event(self, tag: String, turn: u64) -> Option<BackendEvent> {
        match self {
            Self::Shown => Some(BackendEvent::Shown { tag, turn }),
            Self::Waiting => None,
            Self::Refused => Some(BackendEvent::Refused { tag, turn }),
        }
    }
}

pub(crate) trait ToastBackend {
    fn show(&mut self, toast: PreparedToast) -> Answer;
    fn close(&mut self, tag: &str) -> bool;
    fn clear(&mut self);
}

pub(crate) type Told = Arc<dyn Fn(ToastTold) + Send + Sync>;
pub(crate) type EventSink = Arc<dyn Fn(BackendEvent) + Send + Sync>;
type BackendFactory = Arc<dyn Fn(ToastIdentity, EventSink) -> Box<dyn ToastBackend> + Send + Sync>;

enum Command {
    Show(Toast),
    Close(String),
    Clear,
    Finish,
}

struct Worker {
    tx: mpsc::Sender<Command>,
    done: Arc<(Mutex<bool>, Condvar)>,
    handle: Option<JoinHandle<()>>,
}

struct State {
    identity: ToastIdentity,
    told: Told,
    factory: BackendFactory,
    table: Arc<Mutex<TagTable>>,
    worker: Option<Worker>,
    finished: bool,
}

pub struct Toasts {
    state: Mutex<State>,
}

struct DoneGuard(Arc<(Mutex<bool>, Condvar)>);

impl Drop for DoneGuard {
    fn drop(&mut self) {
        let (flag, cvar) = &*self.0;
        *lock(flag) = true;
        cvar.notify_all();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn default_factory() -> BackendFactory {
    Arc::new(|identity, emit| {
        #[cfg(windows)]
        {
            Box::new(win::WinBackend::new(identity, emit))
        }
        #[cfg(target_os = "macos")]
        {
            Box::new(mac::MacBackend::new(identity, emit))
        }
    })
}

fn spawn_worker(identity: ToastIdentity, told: Told, factory: BackendFactory, table: Arc<Mutex<TagTable>>) -> std::io::Result<Worker> {
    let (tx, rx) = mpsc::channel();
    let done = Arc::new((Mutex::new(false), Condvar::new()));
    let done_for_thread = Arc::clone(&done);
    let handle = thread::Builder::new().name("toasts".to_owned()).spawn(move || {
        run_worker(rx, identity, told, factory, table, done_for_thread);
    })?;
    Ok(Worker { tx, done, handle: Some(handle) })
}

fn run_worker(
    rx: mpsc::Receiver<Command>,
    identity: ToastIdentity,
    told: Told,
    factory: BackendFactory,
    table: Arc<Mutex<TagTable>>,
    done: Arc<(Mutex<bool>, Condvar)>,
) {
    let _done = DoneGuard(done);
    let table_for_events = Arc::clone(&table);
    let told_for_close = Arc::clone(&told);
    let emit: EventSink = Arc::new(move |event| match event {
        BackendEvent::Pressed { tag, turn, action } => {
            let id = lock(&table_for_events).lookup_press(&tag, turn);
            if let Some(id) = id {
                told(ToastTold::Pressed { id, action });
            }
        }
        BackendEvent::Shown { tag, turn } => {
            let id = lock(&table_for_events).lookup_turn(&tag, turn);
            if let Some(id) = id {
                told(ToastTold::Shown { id });
            }
        }
        BackendEvent::Refused { tag, turn } => {
            let id = lock(&table_for_events).forget_turn(&tag, turn);
            if let Some(id) = id {
                told(ToastTold::Refused { id });
            }
        }
    });
    let hear = Arc::clone(&emit);
    let mut backend = factory(identity, emit);
    backend.clear();
    let mut turn = 0;
    while let Ok(command) = rx.recv() {
        match command {
            Command::Show(toast) => {
                let (id, mut prepared) = prepare(toast);
                turn += 1;
                prepared.turn = turn;
                let tag = prepared.tag.clone();
                lock(&table).remember(&tag, &id, turn);
                if let Some(event) = backend.show(prepared).event(tag, turn) {
                    hear(event);
                }
            }
            Command::Close(id) => {
                let tag = tag_of(&id);
                lock(&table).forget(&tag);
                if backend.close(&tag) {
                    told_for_close(ToastTold::NeverShown { id });
                }
            }
            Command::Clear => {
                lock(&table).clear();
                backend.clear();
            }
            Command::Finish => {
                lock(&table).clear();
                backend.clear();
                break;
            }
        }
    }
}

impl State {
    fn start(&mut self) -> std::io::Result<()> {
        if self.worker.is_none() {
            let worker = spawn_worker(self.identity.clone(), Arc::clone(&self.told), Arc::clone(&self.factory), Arc::clone(&self.table))?;
            self.worker = Some(worker);
        }
        Ok(())
    }
}

impl Toasts {
    pub fn open(identity: ToastIdentity, told: Arc<dyn Fn(ToastTold) + Send + Sync>) -> Self {
        Self::open_with(identity, told, default_factory())
    }

    pub(crate) fn open_with(identity: ToastIdentity, told: Told, factory: BackendFactory) -> Self {
        Self {
            state: Mutex::new(State {
                identity,
                told,
                factory,
                table: Arc::new(Mutex::new(TagTable::new())),
                worker: None,
                finished: false,
            }),
        }
    }

    pub fn show(&self, toast: Toast) {
        let mut state = lock(&self.state);
        if state.finished {
            return;
        }
        if state.start().is_err() {
            let told = Arc::clone(&state.told);
            drop(state);
            told(ToastTold::Refused { id: toast.id });
            return;
        }
        if let Some(worker) = state.worker.as_ref()
            && let Err(mpsc::SendError(Command::Show(toast))) = worker.tx.send(Command::Show(toast))
        {
            let told = Arc::clone(&state.told);
            drop(state);
            told(ToastTold::Refused { id: toast.id });
        }
    }

    pub fn sweep(&self) {
        let mut state = lock(&self.state);
        if !state.finished {
            let _ = state.start();
        }
    }

    pub fn close(&self, id: &str) {
        let state = lock(&self.state);
        if state.finished {
            return;
        }
        if let Some(worker) = state.worker.as_ref() {
            let _ = worker.tx.send(Command::Close(id.to_owned()));
        }
    }

    pub fn clear(&self) {
        let state = lock(&self.state);
        if state.finished {
            return;
        }
        if let Some(worker) = state.worker.as_ref() {
            let _ = worker.tx.send(Command::Clear);
        }
    }

    pub fn finish(&self, patience: Duration) {
        let worker = {
            let mut state = lock(&self.state);
            state.finished = true;
            lock(&state.table).stop_presses();
            state.worker.take()
        };
        let Some(mut worker) = worker else {
            return;
        };
        let _ = worker.tx.send(Command::Finish);
        drop(worker.tx);
        let (flag, cvar) = &*worker.done;
        let deadline = Instant::now() + patience;
        let mut guard = lock(flag);
        while !*guard {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            if remaining.is_zero() {
                break;
            }
            let (next, result) = cvar.wait_timeout(guard, remaining).unwrap_or_else(PoisonError::into_inner);
            guard = next;
            if result.timed_out() {
                break;
            }
        }
        let finished = *guard;
        drop(guard);
        if finished
            && let Some(handle) = worker.handle.take()
        {
            let _ = handle.join();
        }
    }

    #[cfg(test)]
    pub(crate) fn table_len(&self) -> usize {
        let state = lock(&self.state);
        lock(&state.table).len()
    }

    #[cfg(test)]
    pub(crate) fn lookup_tag(&self, tag: &str) -> Option<String> {
        let state = lock(&self.state);
        lock(&state.table).lookup(tag)
    }

    #[cfg(test)]
    pub(crate) fn worker_started(&self) -> bool {
        lock(&self.state).worker.is_some()
    }
}

impl Drop for Toasts {
    fn drop(&mut self) {
        self.finish(DROP_PATIENCE);
    }
}
