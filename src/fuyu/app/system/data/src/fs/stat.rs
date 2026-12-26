use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, path::to_slash, subscription::Subscription, trace::Touch};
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
    workers: HashMap<(PathBuf, bool), usize>,
    probing: HashSet<Probe>,
    rest: HashMap<Probe, Instant>,
}

#[derive(Clone, Default)]
pub(super) struct Disks(Arc<Mutex<Book>>);

type Wanted = Vec<(usize, PathBuf)>;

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
                move |path| match places.reach(&owner, &to_slash(path), Touch::Read) {
                    Ok(place) => look(&place.path),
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
            if let Some(slot) = self.worker(&root, &wanted, true) {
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
            if let Some(slot) = self.worker(&root, &wanted, false) {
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
    ) -> Option<Subscription> {
        let key = (root.to_owned(), links);
        let mut book = self.lock();
        let now = Instant::now();
        book.rest.retain(|_, until| *until > now);
        let blocked =
            |probe: Probe| book.probing.contains(&probe) || book.rest.contains_key(&probe);
        if (!links && blocked(Probe::Root(root.to_owned())))
            || wanted.iter().all(|(_, path)| {
                blocked(if links {
                    Probe::Link(path.clone())
                } else {
                    Probe::File(path.clone())
                })
            })
            || book.workers.values().sum::<usize>() >= MAX_WORKERS
            || book.workers.get(&key).copied().unwrap_or_default() >= WORKERS_PER_KIND
        {
            return None;
        }
        *book.workers.entry(key.clone()).or_default() += 1;
        let disks = self.clone();
        Some(Subscription::new(move || {
            let mut book = disks.lock();
            if let Some(active) = book.workers.get_mut(&key) {
                *active -= 1;
                if *active == 0 {
                    book.workers.remove(&key);
                }
            }
        }))
    }

    fn probe<T>(&self, key: Probe, deadline: Instant, read: impl FnOnce() -> T) -> Option<T> {
        {
            let mut book = self.lock();
            let now = Instant::now();
            if now >= deadline
                || book.probing.contains(&key)
                || book.rest.get(&key).is_some_and(|end| *end > now)
            {
                return None;
            }
            book.probing.insert(key.clone());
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
            }
        });
        Some(read())
    }

    fn lock(&self) -> MutexGuard<'_, Book> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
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
    Status {
        state,
        kind: None,
        link: false,
        size: 0,
        modified_ms: None,
        others_can_write: None,
        remote: false,
        real: None,
    }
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
                return Status {
                    link,
                    ..unknown(gone(&error))
                };
            }
        }
    } else {
        found
    };
    Status {
        state: State::Present,
        kind: Some(kind(&found)),
        link,
        size: size(&found),
        modified_ms: modified_ms(&found),
        others_can_write: system::others_can_write(path),
        remote: false,
        real: None,
    }
}

#[cfg(test)]
mod tests;
