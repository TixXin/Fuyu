use std::{
    collections::HashMap,
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, path::to_slash, subscription::Subscription};
use fuyu_system_data::fs::{MAX_STAT, State, Status};

use super::{
    Fs, kind,
    leads::{Leads, Plain, Ways},
    modified_ms, size, system,
};

pub(super) const WAIT: Duration = Duration::from_millis(300);
const BACKOFF: Duration = Duration::from_secs(30);

type Look = Arc<dyn Fn(&Path) -> Status + Send + Sync>;
type Alive = Arc<dyn Fn(&Path) -> bool + Send + Sync>;
type Follow = Arc<dyn Fn(&Path, &mut Plain) -> Leads + Send + Sync>;

const WORKERS_PER_KIND: usize = 2;
const MAX_WORKERS: usize = 32;

enum Told {
    Led(usize, Leads),
    Looked(usize, Status),
}

#[derive(Clone, Hash, PartialEq, Eq)]
enum Probe {
    Root(PathBuf),
    File(PathBuf),
    Link(PathBuf),
}

#[derive(Default)]
struct Book {
    workers: HashMap<(PathBuf, bool), Vec<(u64, Instant)>>,
    hired: u64,
    probing: HashMap<Probe, Instant>,
    rest: HashMap<Probe, Instant>,
}

#[derive(Clone, Default)]
pub(super) struct Disks(Arc<(Mutex<Book>, Condvar)>);

type Wanted = Vec<(usize, PathBuf)>;

impl Book {
    fn is_stuck(&self, probe: &Probe, now: Instant) -> bool {
        self.rest.contains_key(probe) || self.probing.get(probe).is_some_and(|until| *until <= now)
    }

    fn has_room(&self, key: &(PathBuf, bool)) -> bool {
        self.workers.values().map(Vec::len).sum::<usize>() < MAX_WORKERS
            && self.workers.get(key).map_or(0, Vec::len) < WORKERS_PER_KIND
    }

    fn room_may_come(&self, key: &(PathBuf, bool), now: Instant) -> bool {
        let moves = |busy: &Vec<(u64, Instant)>| busy.iter().any(|(_, until)| *until > now);
        match self.workers.get(key) {
            Some(busy) if busy.len() >= WORKERS_PER_KIND => moves(busy),
            _ => self.workers.values().any(moves),
        }
    }
}

impl Fs {
    pub fn stat(&self, owner: &str, paths: &[String]) -> Result<Vec<Status>> {
        if paths.len() > MAX_STAT {
            return Err(Error::invalid(format!(
                "one stat takes at most {MAX_STAT} paths"
            )));
        }
        let full = paths
            .iter()
            .map(|path| self.inner.places.absolute(owner, path))
            .collect::<Result<Vec<_>>>()?;
        let (places, owner) = (self.inner.places.clone(), owner.to_owned());
        let look: Look =
            Arc::new(
                move |path| match places.peek(&owner, &to_slash(path)) {
                    Ok(path) => look(&path),
                    Err(_) => unknown(State::Unreachable),
                },
            );
        let alive: Alive = Arc::new(|root| fs::metadata(root).is_ok());
        let network = system::network_places();
        let follow: Follow = Arc::new(move |path, plain| {
            let ways = Ways {
                remote: &network,
                link: &system::link,
                shortcut: &system::shortcut_targets,
            };
            ways.follow(path, plain)
        });
        Ok(self
            .inner
            .disks
            .ask(&full, self.inner.stat_wait, look, alive, follow))
    }
}

impl Disks {
    fn ask(
        &self,
        paths: &[PathBuf],
        wait: Duration,
        look: Look,
        alive: Alive,
        follow: Follow,
    ) -> Vec<Status> {
        let mut answers = vec![unknown(State::Unreachable); paths.len()];
        let mut led: Vec<Option<Leads>> = vec![None; paths.len()];
        let deadline = Instant::now() + wait;
        let mut disks = HashMap::<PathBuf, Wanted>::new();
        for (index, path) in paths.iter().enumerate() {
            disks
                .entry(volume_root(path))
                .or_default()
                .push((index, path.clone()));
        }
        let (send, receive) = mpsc::channel::<Told>();
        for (root, wanted) in disks {
            if Instant::now() >= deadline {
                break;
            }
            if let Some(slot) = self.worker(&root, &wanted, true, deadline) {
                let (disks, wanted) = (self.clone(), wanted.clone());
                let (send, follow) = (send.clone(), follow.clone());
                let _ = thread::Builder::new()
                    .name("fuyu-stat-links".into())
                    .spawn(move || {
                        let _slot = slot;
                        let mut plain = Plain::new();
                        for (index, path) in wanted {
                            let Some(led) =
                                disks.probe(Probe::Link(path.clone()), deadline, || {
                                    follow(&path, &mut plain)
                                })
                            else {
                                continue;
                            };
                            if send.send(Told::Led(index, led)).is_err() {
                                break;
                            }
                        }
                    });
            }
            if let Some(slot) = self.worker(&root, &wanted, false, deadline) {
                let (disks, send) = (self.clone(), send.clone());
                let (look, alive) = (look.clone(), alive.clone());
                let _ = thread::Builder::new()
                    .name("fuyu-stat".into())
                    .spawn(move || {
                        let _slot = slot;
                        let reached =
                            || disks.probe(Probe::Root(root.clone()), deadline, || alive(&root));
                        if reached() != Some(true) {
                            return;
                        }
                        for (index, path) in wanted {
                            let Some(status) =
                                disks.probe(Probe::File(path.clone()), deadline, || look(&path))
                            else {
                                continue;
                            };
                            if status.state == State::Missing && reached() != Some(true) {
                                break;
                            }
                            if send.send(Told::Looked(index, status)).is_err() {
                                break;
                            }
                        }
                    });
            }
        }
        drop(send);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let Ok(told) = receive.recv_timeout(left) else {
                break;
            };
            match told {
                Told::Led(index, leads) => led[index] = Some(leads),
                Told::Looked(index, status) => answers[index] = status,
            }
        }
        for (answer, leads) in answers.iter_mut().zip(led) {
            match leads {
                Some(leads) => {
                    answer.remote = leads.remote;
                    answer.real = leads.real.map(|real| to_slash(&real));
                }
                None => *answer = unknown(State::Unreachable),
            }
        }
        answers
    }

    fn worker(
        &self,
        root: &Path,
        wanted: &[(usize, PathBuf)],
        links: bool,
        deadline: Instant,
    ) -> Option<Subscription> {
        let key = (root.to_owned(), links);
        let mut book = self.lock();
        loop {
            let now = Instant::now();
            book.rest.retain(|_, until| *until > now);
            let stuck = |probe: Probe| book.is_stuck(&probe, now);
            if now >= deadline
                || (!links && stuck(Probe::Root(root.to_owned())))
                || wanted.iter().all(|(_, path)| {
                    stuck(if links {
                        Probe::Link(path.clone())
                    } else {
                        Probe::File(path.clone())
                    })
                })
            {
                return None;
            }
            if book.has_room(&key) {
                break;
            }
            if !book.room_may_come(&key, now) {
                return None;
            }
            book = self.wait(book, deadline - now);
        }
        book.hired += 1;
        let number = book.hired;
        book.workers.entry(key.clone()).or_default().push((number, deadline));
        let disks = self.clone();
        Some(Subscription::new(move || {
            let mut book = disks.lock();
            if let Some(busy) = book.workers.get_mut(&key) {
                busy.retain(|(known, _)| *known != number);
                if busy.is_empty() {
                    book.workers.remove(&key);
                }
            }
            drop(book);
            disks.0.1.notify_all();
        }))
    }

    fn probe<T>(&self, key: Probe, deadline: Instant, read: impl FnOnce() -> T) -> Option<T> {
        {
            let mut book = self.lock();
            loop {
                let now = Instant::now();
                book.rest.retain(|_, until| *until > now);
                if now >= deadline || book.is_stuck(&key, now) {
                    return None;
                }
                let Some(until) = book.probing.get(&key).copied() else { break };
                book = self.wait(book, until.min(deadline) - now);
            }
            book.probing.insert(key.clone(), deadline);
        }
        let _done = Subscription::new({
            let disks = self.clone();
            move || {
                let mut book = disks.lock();
                book.probing.remove(&key);
                let now = Instant::now();
                if now >= deadline {
                    book.rest.insert(key, now + BACKOFF);
                }
                drop(book);
                disks.0.1.notify_all();
            }
        });
        Some(read())
    }

    fn lock(&self) -> MutexGuard<'_, Book> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, book: MutexGuard<'a, Book>, most: Duration) -> MutexGuard<'a, Book> {
        self.0.1.wait_timeout(book, most).unwrap_or_else(PoisonError::into_inner).0
    }
}

pub(super) fn volume_root(path: &Path) -> PathBuf {
    let mut parts = path.components();
    if cfg!(windows) {
        return parts
            .take_while(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
            .collect();
    }
    #[cfg(target_os = "macos")]
    if let Some(volume) = super::mac::mounted_volume(path) {
        return volume;
    }
    let first: PathBuf = parts.by_ref().take(3).collect();
    if first.starts_with("/Volumes") && first.components().count() == 3 {
        first
    } else {
        PathBuf::from("/")
    }
}

fn unknown(state: State) -> Status {
    Status::new(state)
        .with_kind(None)
        .with_link(false)
        .with_size(0)
        .with_modified_ms(None)
        .with_others_can_write(None)
        .with_remote(false)
        .with_real(None)
}

fn gone(error: &io::Error) -> State {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => State::Missing,
        io::ErrorKind::PermissionDenied if cfg!(windows) => State::Present,
        _ => State::Unreachable,
    }
}

fn look(path: &Path) -> Status {
    let found = match fs::symlink_metadata(path) {
        Ok(found) => found,
        #[cfg(target_os = "macos")]
        Err(error)
            if error.kind() == io::ErrorKind::NotFound && super::mac::is_icloud_placeholder(path) =>
        {
            return unknown(State::Unreachable);
        }
        Err(error) => return unknown(gone(&error)),
    };
    let link = found.file_type().is_symlink();
    let found = if link {
        match fs::metadata(path) {
            Ok(target) => target,
            Err(error) => {
                return unknown(gone(&error)).with_link(link);
            }
        }
    } else {
        found
    };
    Status::new(State::Present)
        .with_kind(Some(kind(&found)))
        .with_link(link)
        .with_size(size(&found))
        .with_modified_ms(modified_ms(&found))
        .with_others_can_write(system::others_can_write(path))
        .with_remote(false)
        .with_real(None)
}

#[cfg(test)]
mod tests;
