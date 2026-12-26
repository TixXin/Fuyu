use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{
    kept::restore,
    resume::{PutBack, no_backup, pending, put_data_back, watch_over},
};
use crate::backup::{Trouble, files};

pub const PENDING: &str = "pending.json";
pub const HEALTHY: &str = "healthy";
pub const CLOSED: &str = "closed";
const FAILED: &str = "failed.json";
const QUIT: Duration = Duration::from_secs(60);
const LATE: Duration = Duration::from_secs(600);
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
    #[serde(default)]
    pub made_ms: i64,
    #[serde(default)]
    pub format: u32,
    #[serde(default)]
    pub give_up: bool,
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
    Skipped,
}

impl Seen {
    pub fn once_ended(healthy: &Path) -> Self {
        if healthy.is_file() {
            Self::Healthy
        } else if healthy.with_file_name(CLOSED).is_file() {
            Self::Still
        } else {
            Self::Gone
        }
    }
}

pub trait Start {
    fn seen(&mut self, healthy: &Path, wait: Duration) -> Seen;
}

pub trait Runs {
    fn gone(&self, process: u32, wait: Duration) -> bool;
    fn install(&self, plan: &Plan) -> io::Result<bool>;
    fn restore(&self, plan: &Plan) -> io::Result<()> {
        restore(plan)
    }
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
    #[serde(default)]
    kept: Option<PathBuf>,
    #[serde(default)]
    backup: Option<String>,
    #[serde(default)]
    restored: bool,
    #[serde(default)]
    short: Option<u64>,
    #[serde(default)]
    stuck: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Setback {
    pub version: String,
    pub kept: Option<PathBuf>,
    pub short: Option<u64>,
    pub stuck: bool,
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

pub fn record_restore(work: &Path, result: &Result<String, Trouble>) {
    let Some(mut failed) = failure(work).filter(|failed| !failed.told && failed.kept.is_some()) else { return };
    failed.restored = result.as_ref().is_ok_and(|name| failed.backup.as_ref() == Some(name));
    failed.stuck = result.is_err();
    if let Err(error) = files::write(&work.join(FAILED), &failed) {
        log::warn!("the outcome of restoring the backup could not be recorded: {error}");
    }
}

pub fn news_of_failure(work: &Path) -> Option<Setback> {
    let mut failed = failure(work).filter(|failed| !failed.told)?;
    failed.told = true;
    let _ = files::write(&work.join(FAILED), &failed);
    let kept = if failed.restored { failed.kept } else { None };
    Some(Setback { version: failed.version, kept, short: failed.short, stuck: failed.stuck })
}

pub(super) fn clear(path: &Path) -> io::Result<()> {
    let gone = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    match gone {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub(super) fn note_failure(plan: &Plan, installed: bool, data: PutBack) {
    let short = no_backup(&plan.work);
    let stuck = data == PutBack::Failed;
    let (kept, backup) = match data {
        PutBack::Asked { aside, backup } => (Some(aside), Some(backup)),
        PutBack::Unneeded | PutBack::Failed => (None, None),
    };
    let failed = Failed { version: plan.to.clone(), told: false, installed, kept, backup, restored: false, short, stuck };
    let _ = files::write(&plan.work.join(FAILED), &failed);
}

fn go_back(plan: &Plan, runs: &dyn Runs, installed: bool) -> bool {
    if !plan.give_up {
        let retry = Plan { give_up: true, ..plan.clone() };
        if let Err(error) = files::write(&plan.work.join(PENDING), &retry) {
            log::error!("the rollback could not be recorded: {error}");
            return false;
        }
    }
    let mut restored = runs.restore(plan);
    for _ in 1..TRIES {
        if restored.is_ok() {
            break;
        }
        runs.pause(BETWEEN);
        restored = runs.restore(plan);
    }
    if let Err(error) = restored {
        log::error!("the old program is not back in place: {error}");
        return false;
    }
    let data = if installed { put_data_back(plan) } else { PutBack::Unneeded };
    note_failure(plan, installed, data);
    if let Err(error) = clear(&plan.work.join(PENDING)) {
        log::error!("the rollback is still pending: {error}");
        return false;
    }
    let _ = runs.start(&plan.install.join(&plan.program));
    true
}

pub fn finish(plan: &Plan, runs: &dyn Runs) -> Outcome {
    let Ok(_watching) = watch_over(&plan.work) else { return Outcome::Skipped };
    if pending(&plan.work).as_ref() != Some(plan) {
        return Outcome::Skipped;
    }
    if !runs.gone(plan.waits_for, QUIT) {
        let left_late = runs.gone(plan.waits_for, LATE);
        if plan.give_up {
            return Outcome::StillRunning;
        }
        let _ = clear(&plan.work.join(PENDING));
        if left_late {
            let _ = runs.start(&plan.install.join(&plan.program));
        }
        return Outcome::StillRunning;
    }
    if plan.give_up {
        return Outcome::DidNotStart { restored: go_back(plan, runs, true) };
    }
    if !runs.install(plan).unwrap_or(false) {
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
