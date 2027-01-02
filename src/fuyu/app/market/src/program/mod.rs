mod download;
mod extract;
#[cfg(target_os = "macos")]
mod mac;
mod pins;
mod store;
#[cfg(windows)]
mod win;

#[cfg(test)]
mod tests;

use std::{
    fmt, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use app_system_net::Net;
use tokio::sync::watch;

pub use pins::Package;
pub(crate) use pins::{Kind, executable};
#[cfg(test)]
pub(crate) use pins::for_platform as listed;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Unsupported,
    InvalidTable,
    Unpinned(String),
    Revoked(String),
    Busy,
    Cancelled,
    NoPlugins,
    NoPrevious,
    Handshake,
    Missing,
    BadPath,
    Network(String),
    Status(u16),
    Range,
    Size,
    ArchiveHash,
    Archive,
    Program,
    Signature,
    DiskFull,
    Disk(String),
    Worker(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unpinned(name) => write!(f, "{name} 缺少大小或 SHA-256 / has no size or SHA-256 in this build"),
            Self::DiskFull => f.write_str("磁盘空间不足 / Not enough disk space"),
            Self::Network(why) | Self::Disk(why) | Self::Worker(why) => f.write_str(why),
            Self::Status(code) => write!(f, "the server returned HTTP {code}"),
            Self::Revoked(version) => write!(f, "version {version} has been withdrawn"),
            other => write!(f, "the program cannot be used: {other:?}"),
        }
    }
}

impl std::error::Error for Failure {}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::StorageFull {
            Self::DiskFull
        } else {
            Self::Disk(error.to_string())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub path: PathBuf,
    pub version: String,
    pub protocol: u32,
}

impl Program {
    pub fn check_host(&self, version: &str, protocol: u32) -> Result<(), Failure> {
        let reported = version.strip_prefix('v').unwrap_or(version);
        if reported != self.version || protocol != self.protocol {
            return Err(Failure::Handshake);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Waiting,
    Download(String),
    Import,
    Verify,
    Extract,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub have: u64,
    pub all: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Missing,
    Downloading(Progress),
    Broken(Failure),
    Ready(Program),
}

#[derive(Default, Clone, Debug)]
pub struct Usage {
    pub installed: usize,
    pub running: bool,
    pub installing: bool,
    pub rollback: bool,
    pub revoked: Vec<String>,
}

type Answer = Result<Program, Failure>;
type Done = watch::Sender<Option<Answer>>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Prepare,
    Import(PathBuf),
    Update,
}

struct Job {
    action: Action,
    done: Done,
}

struct Inner {
    kind: &'static Kind,
    home: PathBuf,
    net: Net,
    pins: Vec<Package>,
    sources: Vec<String>,
    usage: Box<dyn Fn() -> Usage + Send + Sync>,
    state: watch::Sender<State>,
    active: Mutex<Option<Program>>,
    job: Mutex<Option<Job>>,
}

#[derive(Clone)]
pub struct Runtime(Arc<Inner>);

#[derive(Clone)]
struct Reporter {
    state: watch::Sender<State>,
    done: Done,
    all: u64,
}

impl Reporter {
    fn interested(&self) -> Result<(), Failure> {
        if self.done.is_closed() { Err(Failure::Cancelled) } else { Ok(()) }
    }

    fn tell(&self, phase: Phase, have: u64) {
        self.state.send_replace(State::Downloading(Progress { phase, have, all: self.all }));
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work).await.map_err(|error| Failure::Worker(error.to_string()))?
}

impl Runtime {
    pub(crate) fn configured(
        kind: &'static Kind,
        data: &Path,
        net: Net,
        usage: impl Fn() -> Usage + Send + Sync + 'static,
        table: &str,
        sources: Vec<String>,
    ) -> Result<Self, Failure> {
        let pins = pins::for_platform(kind, table, std::env::consts::OS, std::env::consts::ARCH)?;
        Self::new(data, net, usage, pins, sources)
    }

    pub async fn refresh(&self) -> Result<(), Failure> {
        let inner = Arc::clone(&self.0);
        blocking(move || {
            if let Err(why) = inner.retry_removal() {
                log::warn!("could not finish removing {}: {why}", inner.kind.name);
            }
            inner.show(&inner.current());
            Ok(())
        }).await
    }

    fn new(
        data: &Path,
        net: Net,
        usage: impl Fn() -> Usage + Send + Sync + 'static,
        pins: Vec<Package>,
        sources: Vec<String>,
    ) -> Result<Self, Failure> {
        let Some(newest) = pins.first().filter(|_| data.is_absolute()) else { return Err(Failure::BadPath) };
        Ok(Self(Arc::new(Inner {
            kind: newest.kind, home: data.join("runtime"), net, pins, sources, usage: Box::new(usage),
            state: watch::channel(State::Missing).0,
            active: Mutex::new(None),
            job: Mutex::new(None),
        })))
    }

    pub fn package(&self) -> &Package {
        &self.0.pins[0]
    }

    pub fn status(&self) -> State {
        self.0.state.borrow().clone()
    }

    pub fn active(&self) -> Option<Program> {
        self.0.active.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn verify_launch(&self, path: &Path) -> Answer {
        let current = self.0.current()?;
        if current.path != path || self.active().as_ref() != Some(&current) {
            return Err(Failure::Program);
        }
        Ok(current)
    }

    pub fn subscribe(&self) -> watch::Receiver<State> {
        self.0.state.subscribe()
    }

    pub async fn program(&self) -> Answer {
        let inner = Arc::clone(&self.0);
        blocking(move || {
            let answer = inner.current();
            let job = inner.job();
            if job.is_none() {
                inner.show(&answer);
            }
            drop(job);
            answer
        }).await
    }

    pub async fn prepare(&self) -> Answer {
        self.run(Action::Prepare).await
    }

    pub async fn import(&self, archive: &Path) -> Answer {
        self.run(Action::Import(archive.to_owned())).await
    }

    pub async fn prefetch(&self) -> Answer {
        self.run(Action::Update).await
    }

    pub async fn activate(&self, candidate: &Program, version: &str, protocol: u32) -> Answer {
        candidate.check_host(version, protocol)?;
        let candidate = candidate.clone();
        let inner = Arc::clone(&self.0);
        blocking(move || inner.switch(Some(candidate))).await
    }

    pub async fn rollback(&self) -> Answer {
        let inner = Arc::clone(&self.0);
        blocking(move || inner.switch(None)).await
    }

    pub async fn keep_up(&self) -> Result<(), Failure> {
        let (inner, newest) = (Arc::clone(&self.0), self.package().clone());
        let active = self.active().ok_or(Failure::Missing)?;
        if active.version != newest.version && !blocking({
            let (inner, version) = (Arc::clone(&inner), newest.version.clone());
            move || inner.turned_down(&version)
        }).await? {
            let candidate = self.prefetch().await?;
            self.activate(&candidate, &newest.version, newest.protocol).await?;
        }
        blocking(move || inner.drop_old()).await
    }

    pub async fn remove(&self) -> Result<(), Failure> {
        let inner = Arc::clone(&self.0);
        blocking(move || inner.remove()).await
    }

    pub async fn usage(&self) -> Result<Usage, Failure> {
        let inner = Arc::clone(&self.0);
        blocking(move || Ok((inner.usage)())).await
    }

    pub async fn cached_bytes(&self) -> Result<u64, Failure> {
        let inner = Arc::clone(&self.0);
        blocking(move || inner.cached_bytes()).await
    }

    async fn run(&self, action: Action) -> Answer {
        loop {
            let mut answer = self.join(&action)?;
            answer.changed().await.map_err(|_| Failure::Cancelled)?;
            let result = answer.borrow_and_update().clone().ok_or(Failure::Cancelled)?;
            if result != Err(Failure::Cancelled) {
                return result;
            }
        }
    }

    fn join(&self, action: &Action) -> Result<watch::Receiver<Option<Answer>>, Failure> {
        let mut slot = self.0.job();
        if let Some(job) = slot.as_ref() {
            if action != &job.action {
                return Err(Failure::Busy);
            }
            return Ok(job.done.subscribe());
        }
        let (done, answer) = watch::channel(None);
        *slot = Some(Job { action: action.clone(), done: done.clone() });
        let action = action.clone();
        let inner = Arc::clone(&self.0);
        tokio::spawn(async move {
            let worker = Arc::clone(&inner);
            let report = Reporter { state: inner.state.clone(), done: done.clone(), all: inner.pins[0].size };
            let (result, shown) = match blocking(move || worker.install(action, &report)).await {
                Ok(pair) => pair,
                Err(why) => {
                    let existing = inner.active.lock().unwrap_or_else(PoisonError::into_inner).clone();
                    let shown = existing.ok_or_else(|| why.clone());
                    (Err(why), shown)
                }
            };
            let mut slot = inner.job();
            *slot = None;
            inner.show(&shown);
            drop(slot);
            done.send_replace(Some(result));
        });
        Ok(answer)
    }
}

impl Inner {
    fn job(&self) -> MutexGuard<'_, Option<Job>> {
        self.job.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn show(&self, result: &Answer) {
        *self.active.lock().unwrap_or_else(PoisonError::into_inner) = result.as_ref().ok().cloned();
        let state = match result {
            Ok(program) => State::Ready(program.clone()),
            Err(Failure::Missing | Failure::Cancelled | Failure::NoPlugins) => State::Missing,
            Err(why) => State::Broken(why.clone()),
        };
        self.state.send_replace(state);
    }

    fn allowed(&self, package: &Package) -> Result<(), Failure> {
        if (self.usage)().revoked.contains(&package.version) {
            return Err(Failure::Revoked(package.version.clone()));
        }
        Ok(())
    }
}
