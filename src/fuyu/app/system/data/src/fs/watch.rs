use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};

use app_system_base::{
    Error, Result,
    flow::Flow,
    oneshot,
    path::{from_slash, to_slash},
    place,
    subscription::Subscription,
    trace::Touch,
};
use fuyu_system_base::Out;
use fuyu_system_data::fs::{Change, ChangeKind, Changed, MAX_WATCHES, Watch};

use super::{
    Fs,
    system::{Ears, Stop},
};

const MERGE: Duration = Duration::from_millis(100);
pub(super) const SWEEP: Duration = Duration::from_secs(5);
const MAX_WATCHED: usize = 50_000;
const MAX_GROWN: usize = 4 * MAX_WATCHED;
const MAX_TOLD: usize = 1_000;

pub(super) enum Woke {
    Changed,
    Quiet,
    Stopped,
}

pub(super) struct Watching {
    pub owner: String,
    pub stop: Stop,
    pub ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    dir: bool,
    len: u64,
    modified: Option<SystemTime>,
}

type Seen = BTreeMap<PathBuf, Stamp>;

struct Target {
    root: PathBuf,
    only: Option<OsString>,
    recursive: bool,
    most: usize,
}

impl Target {
    fn of(path: &Path, recursive: bool) -> Result<Self> {
        if path.is_dir() {
            return Ok(Self {
                root: path.to_owned(),
                only: None,
                recursive,
                most: MAX_WATCHED,
            });
        }
        match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) if parent.is_dir() => Ok(Self {
                root: parent.to_owned(),
                only: Some(name.to_owned()),
                recursive: false,
                most: MAX_WATCHED,
            }),
            _ => Err(Error::not_found(format!(
                "{} has no folder to watch",
                path.display()
            ))),
        }
    }

    fn scan(&self) -> io::Result<Seen> {
        let mut seen = Seen::new();
        if let Some(only) = &self.only {
            fs::metadata(&self.root)?;
            match fs::symlink_metadata(self.root.join(only)) {
                Ok(found) => {
                    seen.insert(PathBuf::from(only), stamp(&found));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            return Ok(seen);
        }
        let mut folders = vec![PathBuf::new()];
        while let Some(folder) = folders.pop() {
            let entries = match fs::read_dir(self.root.join(&folder)) {
                Ok(entries) => entries,
                Err(error) if folder.as_os_str().is_empty() => return Err(error),
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let relative = folder.join(entry.file_name());
                let Ok(found) = fs::symlink_metadata(entry.path()) else {
                    continue;
                };
                if self.recursive && found.is_dir() {
                    folders.push(relative.clone());
                }
                seen.insert(relative, stamp(&found));
                if seen.len() > self.most {
                    return Ok(seen);
                }
            }
        }
        Ok(seen)
    }
}

fn stamp(found: &fs::Metadata) -> Stamp {
    let dir = found.is_dir();
    Stamp {
        dir,
        len: if dir { 0 } else { found.len() },
        modified: found.modified().ok().filter(|_| !dir),
    }
}

fn differences(before: &Seen, after: &Seen) -> Vec<(PathBuf, ChangeKind, bool)> {
    let mut found = Vec::new();
    for (path, old) in before {
        match after.get(path) {
            None => found.push((path.clone(), ChangeKind::Removed, old.dir)),
            Some(new) if new.dir != old.dir => {
                found.push((path.clone(), ChangeKind::Removed, old.dir));
                found.push((path.clone(), ChangeKind::Created, new.dir));
            }
            Some(new) if new != old => found.push((path.clone(), ChangeKind::Modified, new.dir)),
            Some(_) => {}
        }
    }
    for (path, new) in after {
        if !before.contains_key(path) {
            found.push((path.clone(), ChangeKind::Created, new.dir));
        }
    }
    found
}

struct Listener {
    target: Target,
    asked: String,
    seen: Seen,
    cost: Duration,
    out: Out<Changed>,
}

impl Listener {
    fn name(&self, relative: &Path) -> String {
        if self.target.only.is_some() {
            return self.asked.clone();
        }
        let relative = to_slash(relative);
        match self.asked.trim_end_matches('/') {
            "." => relative,
            base => format!("{base}/{relative}"),
        }
    }

    fn look(&mut self) -> bool {
        let began = Instant::now();
        let scanned = self.target.scan();
        self.cost = began.elapsed();
        let (after, gone) = match scanned {
            Ok(after) if after.len() > self.target.most => return true,
            Ok(after) => (after, false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Seen::new(), true),
            Err(_) => return true,
        };
        let changes: Vec<Change> = differences(&self.seen, &after)
            .into_iter()
            .map(|(path, kind, dir)| Change {
                path: self.name(&path),
                kind,
                dir,
            })
            .collect();
        self.seen = after;
        let mut parts = changes.chunks(MAX_TOLD).peekable();
        if parts.peek().is_none() && gone {
            self.tell(Vec::new(), true);
        }
        while let Some(part) = parts.next() {
            self.tell(part.to_vec(), gone && parts.peek().is_none());
        }
        !gone
    }

    fn tell(&self, changes: Vec<Change>, gone: bool) {
        let _ = self.out.send(&Changed {
            path: self.asked.clone(),
            changes,
            gone,
        });
    }

    fn run(mut self, mut ears: Ears, sweep: Duration) {
        loop {
            match ears.wait(sweep.max(self.cost * 50)) {
                Woke::Stopped => return,
                Woke::Changed => {
                    if ears.stopped_within(MERGE.max(self.cost * 10)) {
                        return;
                    }
                }
                Woke::Quiet => {}
            }
            if !self.look() {
                return;
            }
        }
    }
}

impl Fs {
    pub fn watch(&self, owner: &str, request: Watch, out: Out<Changed>) -> Flow {
        let (fs, owner) = (self.clone(), owner.to_owned());
        Box::pin(async move {
            let stop = Stop::new()?;
            let id = fs.number();
            {
                let mut watches = fs.watches();
                let held = watches.values().filter(|one| one.owner == owner).count();
                if held >= MAX_WATCHES {
                    return Err(
                        Error::busy(format!("a plugin can hold {MAX_WATCHES} watches")).into(),
                    );
                }
                let watching = Watching {
                    owner: owner.clone(),
                    stop: stop.clone(),
                    ready: false,
                };
                watches.insert(id, watching);
            }
            let held = {
                let (fs, stop) = (fs.clone(), stop.clone());
                Subscription::new(move || {
                    stop.set();
                    fs.watches().remove(&id);
                })
            };
            let (give, take) = oneshot::channel();
            thread::Builder::new()
                .name("fuyu-watch".into())
                .spawn(move || match fs.start(&owner, &request, &stop, out) {
                    Ok((listener, ears)) => {
                        if let Some(watching) = fs.watches().get_mut(&id) {
                            watching.ready = true;
                        }
                        give.send(Ok(()));
                        drop(fs);
                        listener.run(ears, SWEEP);
                    }
                    Err(error) => give.send(Err(error)),
                })
                .map_err(|error| Error::failed(error.to_string()))?;
            take.await
                .unwrap_or_else(|| Err(Error::failed("the watch did not start")))?;
            std::future::pending::<()>().await;
            drop(held);
            Ok(())
        })
    }

    fn start(
        &self,
        owner: &str,
        request: &Watch,
        stop: &Stop,
        out: Out<Changed>,
    ) -> Result<(Listener, Ears)> {
        let path = self
            .inner
            .places
            .follow(owner, &request.path, Touch::Read)?
            .path;
        let mut target = Target::of(&path, request.recursive)?;
        let ears = Ears::open(&target.root, target.recursive, stop);
        let failed = |error: io::Error| place::failed(&target.root, &error);
        let seen = target.scan().map_err(failed)?;
        if seen.len() > MAX_WATCHED {
            return Err(Error::busy(format!(
                "there are more than {MAX_WATCHED} things below {}",
                target.root.display()
            )));
        }
        target.most = MAX_GROWN;
        let asked = if cfg!(windows) {
            to_slash(&from_slash(&request.path))
        } else {
            request.path.clone()
        };
        let listener = Listener {
            target,
            asked,
            seen,
            cost: Duration::ZERO,
            out,
        };
        Ok((listener, ears))
    }
}

#[cfg(test)]
mod tests;
