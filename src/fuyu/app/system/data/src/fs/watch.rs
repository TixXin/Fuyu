use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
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

const MAX_SCANS: usize = 8;

#[derive(Clone, Default)]
pub(super) struct Scans(Arc<AtomicUsize>);

impl Scans {
    fn enter(&self) -> Option<Subscription> {
        self.0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_SCANS).then_some(n + 1)
            })
            .ok()?;
        let active = Arc::clone(&self.0);
        Some(Subscription::new(move || {
            active.fetch_sub(1, Ordering::AcqRel);
        }))
    }
}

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

    fn scan(
        &self,
        before: &Seen,
        stop: &Stop,
        read_dir: impl Fn(&Path) -> io::Result<fs::ReadDir>,
    ) -> io::Result<Seen> {
        let retain = |prefix: &Path, seen: &mut Seen| {
            for (path, old) in before.range(prefix.to_owned()..) {
                if !path.starts_with(prefix) || stop.is_set() || seen.len() > self.most {
                    break;
                }
                seen.entry(path.clone()).or_insert(*old);
            }
        };
        let mut seen = Seen::new();
        if stop.is_set() {
            return Ok(seen);
        }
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
            if stop.is_set() || seen.len() > self.most {
                break;
            }
            let entries = match read_dir(&self.root.join(&folder)) {
                Ok(entries) => entries,
                Err(error) if folder.as_os_str().is_empty() => return Err(error),
                Err(_) => {
                    retain(&folder, &mut seen);
                    continue;
                }
            };
            for entry in entries {
                if stop.is_set() || seen.len() > self.most {
                    return Ok(seen);
                }
                let Ok(entry) = entry else {
                    retain(&folder, &mut seen);
                    break;
                };
                let relative = folder.join(entry.file_name());
                let Ok(found) = fs::symlink_metadata(entry.path()) else {
                    retain(&relative, &mut seen);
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

fn differences(
    before: &Seen,
    after: &Seen,
    stop: &Stop,
    mut found: impl FnMut(&Path, ChangeKind, bool) -> Result<()>,
) -> Result<()> {
    for (path, old) in before {
        if stop.is_set() {
            return Ok(());
        }
        match after.get(path) {
            None => found(path, ChangeKind::Removed, old.dir)?,
            Some(new) if new.dir != old.dir => {
                found(path, ChangeKind::Removed, old.dir)?;
                found(path, ChangeKind::Created, new.dir)?;
            }
            Some(new) if new != old => found(path, ChangeKind::Modified, new.dir)?,
            Some(_) => {}
        }
    }
    for (path, new) in after {
        if stop.is_set() {
            return Ok(());
        }
        if !before.contains_key(path) {
            found(path, ChangeKind::Created, new.dir)?;
        }
    }
    Ok(())
}

struct Listener {
    stop: Stop,
    scans: Scans,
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

    fn look(&mut self) -> Result<bool> {
        if self.stop.is_set() {
            return Ok(false);
        }
        let Some(_slot) = self.scans.enter() else {
            return Ok(true);
        };
        let began = Instant::now();
        let scanned = self
            .target
            .scan(&self.seen, &self.stop, |path| fs::read_dir(path));
        self.cost = began.elapsed();
        if self.stop.is_set() {
            return Ok(false);
        }
        let (after, gone) = match scanned {
            Ok(after) if after.len() > self.target.most => {
                return Err(Error::busy(format!(
                    "more than {} entries are now below {}",
                    self.target.most,
                    self.target.root.display()
                )));
            }
            Ok(after) => (after, false),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                (Seen::new(), true)
            }
            Err(_) => return Ok(true),
        };
        let mut changes = Vec::new();
        differences(&self.seen, &after, &self.stop, |path, kind, dir| {
            if changes.len() == MAX_TOLD {
                self.tell(std::mem::take(&mut changes), false)?;
            }
            changes.push(Change {
                path: self.name(path),
                kind,
                dir,
            });
            Ok(())
        })?;
        if !changes.is_empty() || gone {
            self.tell(changes, gone)?;
        }
        self.seen = after;
        Ok(!gone && !self.stop.is_set())
    }

    fn tell(&self, changes: Vec<Change>, gone: bool) -> Result<()> {
        if self.stop.is_set() {
            return Ok(());
        }
        self.out
            .send(&Changed {
                path: self.asked.clone(),
                changes,
                gone,
            })
            .map_err(|failure| Error::failed(failure.message))
    }

    fn run(mut self, mut ears: Ears, sweep: Duration) -> Result<()> {
        loop {
            match ears.wait(sweep.max(self.cost * 50)) {
                Woke::Stopped => return Ok(()),
                Woke::Changed => {
                    if ears.stopped_within(MERGE.max(self.cost * 10)) {
                        return Ok(());
                    }
                }
                Woke::Quiet => {}
            }
            if !self.look()? {
                return Ok(());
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
                .spawn(move || {
                    let cleanup = {
                        let fs = fs.clone();
                        Subscription::new(move || {
                            fs.watches().remove(&id);
                        })
                    };
                    let result =
                        fs.start(&owner, &request, &stop, out)
                            .and_then(|(listener, ears)| {
                                if let Some(watching) = fs.watches().get_mut(&id) {
                                    watching.ready = true;
                                } else {
                                    return Ok(());
                                }
                                listener.run(ears, SWEEP)
                            });
                    drop(cleanup);
                    give.send(result);
                })
                .map_err(|error| Error::failed(error.to_string()))?;
            let result = take
                .await
                .unwrap_or_else(|| Err(Error::failed("the watch did not finish")));
            drop(held);
            Ok(result?)
        })
    }

    fn start(
        &self,
        owner: &str,
        request: &Watch,
        stop: &Stop,
        out: Out<Changed>,
    ) -> Result<(Listener, Ears)> {
        let _slot = self
            .inner
            .scans
            .enter()
            .ok_or_else(|| Error::busy("too many folders are being scanned"))?;
        if stop.is_set() {
            return Err(Error::gone("the watch was stopped"));
        }
        let path = self
            .inner
            .places
            .follow(owner, &request.path, Touch::Read)?
            .path;
        let mut target = Target::of(&path, request.recursive)?;
        if stop.is_set() {
            return Err(Error::gone("the watch was stopped"));
        }
        let ears = Ears::open(&target.root, target.recursive, stop);
        let failed = |error: io::Error| place::failed(&target.root, &error);
        let seen = target
            .scan(&Seen::new(), stop, |path| fs::read_dir(path))
            .map_err(failed)?;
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
            stop: stop.clone(),
            scans: self.inner.scans.clone(),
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
