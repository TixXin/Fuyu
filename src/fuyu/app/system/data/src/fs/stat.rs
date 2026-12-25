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

type Look = Arc<dyn Fn(&Path) -> Status + Send + Sync>;
type Alive = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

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
        Ok(self
            .inner
            .disks
            .ask(&full, self.inner.stat_wait, look, alive))
    }
}

impl Disks {
    fn ask(&self, paths: &[PathBuf], wait: Duration, look: Look, alive: Alive) -> Vec<Status> {
        let mut answers = vec![unknown(State::Unreachable); paths.len()];
        let mut disks: HashMap<PathBuf, Vec<(usize, PathBuf)>> = HashMap::new();
        {
            let now = Instant::now();
            let mut stuck = self.stuck();
            stuck.retain(|_, until| *until > now);
            for (index, path) in paths.iter().enumerate() {
                let root = volume_root(path);
                if !stuck.contains_key(&root) {
                    disks.entry(root).or_default().push((index, path.clone()));
                }
            }
        }
        let (send, receive) = mpsc::channel::<(PathBuf, Option<(usize, Status)>)>();
        let mut silent: HashSet<PathBuf> = disks.keys().cloned().collect();
        let deadline = Instant::now() + wait;
        for (root, wanted) in disks {
            let (send, look, alive) = (send.clone(), Arc::clone(&look), Arc::clone(&alive));
            let _ = thread::Builder::new()
                .name("fuyu-stat".into())
                .spawn(move || {
                    let there = alive(&root);
                    if send.send((root.clone(), None)).is_err() || !there {
                        return;
                    }
                    for (index, path) in wanted {
                        let status = look(&path);
                        if status.state == State::Missing && !alive(&root) {
                            return;
                        }
                        if send.send((root.clone(), Some((index, status)))).is_err() {
                            return;
                        }
                    }
                });
        }
        drop(send);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let Ok((root, answer)) = receive.recv_timeout(left) else {
                break;
            };
            silent.remove(&root);
            if let Some((index, status)) = answer {
                answers[index] = status;
            }
        }
        let until = Instant::now() + BACKOFF;
        self.stuck()
            .extend(silent.into_iter().map(|root| (root, until)));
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
