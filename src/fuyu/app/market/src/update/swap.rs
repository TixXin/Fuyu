use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::backup::files;

pub const PENDING: &str = "pending.json";
pub const HEALTHY: &str = "healthy";
const PREVIOUS: &str = "previous";
const FAILED: &str = "failed.json";
const QUIT: Duration = Duration::from_secs(60);
const START: Duration = Duration::from_secs(120);
const TRIES: u32 = 40;
const BETWEEN: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub from: String,
    pub to: String,
    pub install: PathBuf,
    pub program: String,
    pub installer: PathBuf,
    pub work: PathBuf,
    pub waits_for: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Healthy,
    Gone,
    Still,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Updated,
    NotConfirmed,
    NotInstalled { restored: bool },
    DidNotStart { restored: bool },
    StillRunning,
}

pub trait Start {
    fn seen(&mut self, healthy: &Path, wait: Duration) -> Seen;
}

pub trait Runs {
    fn gone(&self, process: u32, wait: Duration) -> bool;
    fn install(&self, installer: &Path) -> io::Result<bool>;
    fn start(&self, program: &Path) -> io::Result<Box<dyn Start>>;
    fn pause(&self, wait: Duration) {
        std::thread::sleep(wait);
    }
}

#[derive(Serialize, Deserialize)]
struct Failed {
    version: String,
    #[serde(default)]
    told: bool,
    #[serde(default)]
    installed: bool,
}

fn failure(work: &Path) -> Option<Failed> {
    files::read::<Failed>(&work.join(FAILED)).ok().flatten()
}

pub fn failed_version(work: &Path) -> Option<String> {
    failure(work).map(|failed| failed.version)
}

pub fn last_failure(work: &Path) -> Option<(String, bool)> {
    failure(work).map(|failed| (failed.version, failed.installed))
}

pub fn news_of_failure(work: &Path) -> Option<String> {
    let failed = failure(work).filter(|failed| !failed.told)?;
    let _ = files::write(&work.join(FAILED), &Failed { told: true, version: failed.version.clone(), installed: failed.installed });
    Some(failed.version)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    files::folder(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (kind, to) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

fn clear(path: &Path) -> io::Result<()> {
    let gone = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    match gone {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub fn keep_previous(plan: &Plan) -> io::Result<()> {
    let previous = plan.work.join(PREVIOUS);
    if plan.work.starts_with(&plan.install) || plan.install.starts_with(&plan.work) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the program and its old copy are in each other"));
    }
    clear(&previous)?;
    copy_tree(&plan.install, &previous)?;
    files::write(&plan.work.join(PENDING), plan)?;
    clear(&plan.work.join(HEALTHY))
}

pub fn restore(plan: &Plan) -> io::Result<()> {
    let previous = plan.work.join(PREVIOUS);
    if !previous.join(&plan.program).is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "there is no old copy"));
    }
    let mut failed = None;
    for entry in std::fs::read_dir(&previous)? {
        let entry = entry?;
        if let Err(error) = put_back(&entry.path(), &plan.install.join(entry.file_name())) {
            failed.get_or_insert(error);
        }
    }
    failed.map_or(Ok(()), Err)
}

fn put_back(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        clear(to)?;
        return copy_tree(from, to);
    }
    if std::fs::read(to).is_ok_and(|now| std::fs::read(from).is_ok_and(|was| now == was)) {
        return Ok(());
    }
    clear(to)?;
    if let Some(folder) = to.parent() {
        files::folder(folder)?;
    }
    std::fs::copy(from, to).map(drop)
}

fn go_back(plan: &Plan, runs: &dyn Runs, installed: bool) -> bool {
    let mut restored = restore(plan);
    for _ in 1..TRIES {
        if restored.is_ok() {
            break;
        }
        runs.pause(BETWEEN);
        restored = restore(plan);
    }
    let _ = files::write(&plan.work.join(FAILED), &Failed { version: plan.to.clone(), told: false, installed });
    let _ = clear(&plan.work.join(PENDING));
    let _ = runs.start(&plan.install.join(&plan.program));
    restored.is_ok()
}

pub fn finish(plan: &Plan, runs: &dyn Runs) -> Outcome {
    if !runs.gone(plan.waits_for, QUIT) {
        let _ = clear(&plan.work.join(PENDING));
        return Outcome::StillRunning;
    }
    if !runs.install(&plan.installer).unwrap_or(false) {
        return Outcome::NotInstalled { restored: go_back(plan, runs, false) };
    }
    let seen = match runs.start(&plan.install.join(&plan.program)) {
        Ok(mut started) => started.seen(&plan.work.join(HEALTHY), START),
        Err(_) => Seen::Gone,
    };
    match seen {
        Seen::Gone => Outcome::DidNotStart { restored: go_back(plan, runs, true) },
        Seen::Still => Outcome::NotConfirmed,
        Seen::Healthy => {
            let _ = clear(&plan.work.join(FAILED));
            let _ = clear(&plan.work.join(PENDING));
            Outcome::Updated
        }
    }
}
