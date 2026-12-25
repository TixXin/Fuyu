use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, path::to_slash, trace::Touch};
use fuyu_system_data::fs::{MAX_STAT, State, Status};

use super::{Fs, kind, modified_ms, size, system};

pub(super) const WAIT: Duration = Duration::from_millis(300);
const BACKOFF: Duration = Duration::from_secs(30);
const MAX_LINKS: usize = 40;

type Look = Arc<dyn Fn(&Path) -> Status + Send + Sync>;
type Alive = Arc<dyn Fn(&Path) -> bool + Send + Sync>;
type Follow = Arc<dyn Fn(&Path) -> Leads + Send + Sync>;

#[derive(Clone, Default)]
struct Leads {
    remote: bool,
    real: Option<PathBuf>,
}

enum Step {
    Link(PathBuf),
    Network(PathBuf),
    End(PathBuf),
}

enum Told {
    Led(usize, Leads),
    Reached(PathBuf),
    Looked(PathBuf, usize, Status),
}

fn leads(
    path: &Path,
    remote: &dyn Fn(&Path) -> bool,
    link: &dyn Fn(&Path) -> Option<PathBuf>,
) -> Leads {
    let mut path = path.to_path_buf();
    let mut followed = false;
    for _ in 0..MAX_LINKS {
        let (end, far) = match step(&path, remote, link) {
            Step::Link(next) => {
                path = next;
                followed = true;
                continue;
            }
            Step::Network(end) => (end, true),
            Step::End(end) => (end, false),
        };
        return Leads {
            remote: far,
            real: followed.then_some(end),
        };
    }
    Leads::default()
}

fn step(
    path: &Path,
    remote: &dyn Fn(&Path) -> bool,
    link: &dyn Fn(&Path) -> Option<PathBuf>,
) -> Step {
    let mut at = PathBuf::new();
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        match part {
            Component::CurDir => continue,
            Component::ParentDir => {
                at.pop();
                continue;
            }
            Component::Prefix(_) => {
                at.push(part);
                continue;
            }
            Component::RootDir | Component::Normal(_) => at.push(part),
        }
        if remote(&at) {
            return Step::Network(joined(at, parts.as_path()));
        }
        if let Some(target) = link(&at) {
            at.pop();
            return Step::Link(joined(at.join(target), parts.as_path()));
        }
    }
    Step::End(at)
}

fn joined(base: PathBuf, rest: &Path) -> PathBuf {
    if rest.as_os_str().is_empty() {
        base
    } else {
        base.join(rest)
    }
}

#[derive(Default)]
pub(super) struct Disks {
    stuck: Mutex<HashMap<PathBuf, Instant>>,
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
                move |path| match places.reach(&owner, &to_slash(path), Touch::Read) {
                    Ok(place) => look(&place.path),
                    Err(_) => unknown(State::Unreachable),
                },
            );
        let alive: Alive = Arc::new(|root| fs::metadata(root).is_ok());
        let network = system::network_places();
        let follow: Follow =
            Arc::new(move |path| leads(path, &network, &|place| fs::read_link(place).ok()));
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
        let mut led = vec![Leads::default(); paths.len()];
        let mut disks: HashMap<PathBuf, (bool, Vec<(usize, PathBuf)>)> = HashMap::new();
        {
            let now = Instant::now();
            let mut stuck = self.stuck();
            stuck.retain(|_, until| *until > now);
            for (index, path) in paths.iter().enumerate() {
                let root = volume_root(path);
                let left_alone = stuck.contains_key(&root);
                let disk = disks
                    .entry(root)
                    .or_insert_with(|| (left_alone, Vec::new()));
                disk.1.push((index, path.clone()));
            }
        }
        let (send, receive) = mpsc::channel::<Told>();
        let mut silent: HashSet<PathBuf> = disks
            .iter()
            .filter(|(_, (left_alone, _))| !left_alone)
            .map(|(root, _)| root.clone())
            .collect();
        let deadline = Instant::now() + wait;
        for (root, (left_alone, wanted)) in disks {
            let (send, look) = (send.clone(), Arc::clone(&look));
            let (alive, follow) = (Arc::clone(&alive), Arc::clone(&follow));
            let _ = thread::Builder::new()
                .name("fuyu-stat".into())
                .spawn(move || {
                    for (index, path) in &wanted {
                        if send.send(Told::Led(*index, follow(path))).is_err() {
                            return;
                        }
                    }
                    if left_alone {
                        return;
                    }
                    let there = alive(&root);
                    if send.send(Told::Reached(root.clone())).is_err() || !there {
                        return;
                    }
                    for (index, path) in wanted {
                        let status = look(&path);
                        if status.state == State::Missing && !alive(&root) {
                            return;
                        }
                        let told = Told::Looked(root.clone(), index, status);
                        if send.send(told).is_err() {
                            return;
                        }
                    }
                });
        }
        drop(send);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let Ok(told) = receive.recv_timeout(left) else {
                break;
            };
            match told {
                Told::Led(index, leads) => led[index] = leads,
                Told::Reached(root) => {
                    silent.remove(&root);
                }
                Told::Looked(root, index, status) => {
                    silent.remove(&root);
                    answers[index] = status;
                }
            }
        }
        let until = Instant::now() + BACKOFF;
        self.stuck()
            .extend(silent.into_iter().map(|root| (root, until)));
        for (answer, leads) in answers.iter_mut().zip(led) {
            answer.remote = leads.remote;
            answer.real = leads.real.map(|real| to_slash(&real));
        }
        answers
    }

    fn stuck(&self) -> MutexGuard<'_, HashMap<PathBuf, Instant>> {
        self.stuck.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn volume_root(path: &Path) -> PathBuf {
    let mut parts = path.components();
    if cfg!(windows) {
        return parts
            .take_while(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
            .collect();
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
