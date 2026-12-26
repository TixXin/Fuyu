use std::{
    fs::{File, TryLockError},
    path::{Path, PathBuf},
};

use super::{
    kept::restore,
    swap::{HEALTHY, PENDING, Plan, clear, note_failure},
};
use crate::backup::{Backups, Reason, files, scan};

pub const TRIES: &str = "tries";
pub const FORMAT: &str = "format";
const WATCHING: &str = "watching.lock";
const MOST_STARTS: u32 = 2;
const ASIDE: &str = "newer-data-";

#[derive(Debug, PartialEq, Eq)]
pub enum Resume {
    Open,
    HandBack(Plan),
}

fn lock_file(work: &Path) -> std::io::Result<File> {
    File::options().create(true).truncate(false).write(true).open(work.join(WATCHING))
}

pub(super) fn watch_over(work: &Path) -> Option<File> {
    let file = lock_file(work).ok()?;
    file.try_lock().ok().map(|()| file)
}

fn is_watched(work: &Path) -> bool {
    lock_file(work).is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

pub fn pending(work: &Path) -> Option<Plan> {
    files::read(&work.join(PENDING)).ok().flatten()
}

pub fn waits_to_be_confirmed(work: &Path, version: &str) -> bool {
    pending(work).is_some_and(|plan| plan.to == version) && !work.join(HEALTHY).is_file()
}

pub fn confirm(work: &Path, version: &str) -> std::io::Result<()> {
    if !waits_to_be_confirmed(work, version) {
        return Ok(());
    }
    std::fs::write(work.join(HEALTHY), version)?;
    for left in [PENDING, TRIES, FORMAT] {
        clear(&work.join(left))?;
    }
    Ok(())
}

fn number(at: &Path) -> Option<u32> {
    std::fs::read_to_string(at).ok()?.trim().parse().ok()
}

pub fn resume(work: &Path, version: &str, install: &Path, format: u32, process: u32) -> Resume {
    let Some(mut plan) = pending(work).filter(|plan| plan.install == install) else { return Resume::Open };
    if work.join(HEALTHY).is_file() {
        let _ = clear(&work.join(PENDING));
        return Resume::Open;
    }
    let is_new = plan.to == version;
    if is_new {
        let _ = std::fs::write(work.join(FORMAT), format.to_string());
    }
    if is_watched(work) {
        return Resume::Open;
    }
    if is_new {
        let starts = number(&work.join(TRIES)).unwrap_or(0) + 1;
        let _ = std::fs::write(work.join(TRIES), starts.to_string());
        if starts <= MOST_STARTS {
            return Resume::Open;
        }
        (plan.give_up, plan.waits_for) = (true, process);
        return match files::write(&work.join(PENDING), &plan) {
            Ok(()) => Resume::HandBack(plan),
            Err(_) => Resume::Open,
        };
    }
    if plan.from == version {
        let _ = restore(&plan);
        if let Some(aside) = put_data_back(&plan) {
            note_failure(&plan, true, Some(aside));
        }
    }
    let _ = clear(&work.join(PENDING));
    Resume::Open
}

fn unused(work: &Path, version: &str) -> PathBuf {
    let mut aside = work.join(format!("{ASIDE}{version}"));
    let mut number = 1;
    while aside.exists() {
        number += 1;
        aside = work.join(format!("{ASIDE}{version}-{number}"));
    }
    aside
}

fn set_aside(data: &Path, aside: &Path) -> std::io::Result<()> {
    for path in scan::scan(data)?.files.into_keys() {
        let to = aside.join(&path);
        if let Some(folder) = to.parent() {
            files::folder(folder)?;
        }
        std::fs::copy(data.join(&path), to)?;
    }
    Ok(())
}

pub(super) fn put_data_back(plan: &Plan) -> Option<PathBuf> {
    if number(&plan.work.join(FORMAT)) == Some(plan.format) {
        return None;
    }
    let data = plan.work.parent()?;
    let unasked = |_: &Path| Ok(u64::MAX);
    let backups = Backups::new(data, &unasked);
    let before = backups.list().into_iter().find(|backup| {
        backup.reason == Reason::Update && backup.version == plan.to && backup.made_ms >= plan.made_ms
    })?;
    let aside = unused(&plan.work, &plan.to);
    set_aside(data, &aside).ok()?;
    backups.ask_restore(&before.name).ok()?;
    Some(aside)
}
