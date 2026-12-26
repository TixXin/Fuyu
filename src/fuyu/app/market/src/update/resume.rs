use std::{
    fs::{File, TryLockError},
    io,
    path::{Path, PathBuf},
};

use super::{
    kept::restore,
    swap::{HEALTHY, PENDING, Plan, clear, note_failure},
};
use crate::backup::{Backups, Reason, Trouble, files, scan};

pub const TRIES: &str = "tries";
pub const FORMAT: &str = "format";
pub const SHORT: &str = "no-backup";
const ASKED: &str = "put-back";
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
    let Some(plan) = pending(work).filter(|plan| plan.install == install) else { return Resume::Open };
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
        return if starts <= MOST_STARTS { Resume::Open } else { give_up(work, plan, process) };
    }
    if plan.from == version {
        if cfg!(not(target_os = "macos")) {
            let _ = restore(&plan);
        }
        let data = put_data_back(&plan);
        if data != PutBack::Unneeded {
            note_failure(&plan, true, data);
        }
    }
    let _ = clear(&work.join(PENDING));
    Resume::Open
}

fn give_up(work: &Path, mut plan: Plan, process: u32) -> Resume {
    (plan.give_up, plan.waits_for) = (true, process);
    match files::write(&work.join(PENDING), &plan) {
        Ok(()) => Resume::HandBack(plan),
        Err(_) => Resume::Open,
    }
}

pub fn safe_to_change(work: &Path, version: &str, format: u32, room: &dyn Fn(&Path) -> io::Result<u64>) -> Result<(), Trouble> {
    let Some(plan) = pending(work).filter(|plan| plan.to == version && plan.format < format) else { return Ok(()) };
    let Some(data) = work.parent() else { return Ok(()) };
    if scan::scan(data)?.files.is_empty() {
        return Ok(());
    }
    let backups = Backups::new(data, room);
    let is_this_one = |backup: &crate::backup::Backup| {
        backup.reason == Reason::Update && backup.version == version && backup.made_ms >= plan.made_ms
    };
    if backups.list().iter().any(is_this_one) {
        return Ok(());
    }
    backups.make(version, Reason::Update, None).map(drop)
}

pub fn turn_back(work: &Path, short: u64, process: u32) -> Resume {
    let _ = std::fs::write(work.join(SHORT), short.to_string());
    match pending(work) {
        Some(plan) if !is_watched(work) => give_up(work, plan, process),
        _ => Resume::Open,
    }
}

pub(super) fn no_backup(work: &Path) -> Option<u64> {
    std::fs::read_to_string(work.join(SHORT)).ok()?.trim().parse().ok()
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

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PutBack {
    Unneeded,
    Asked(PathBuf),
    Failed,
}

pub(super) fn put_data_back(plan: &Plan) -> PutBack {
    let asked = plan.work.join(ASKED);
    let is_done = std::fs::read_to_string(&asked).is_ok_and(|text| text.trim() == plan.made_ms.to_string());
    if is_done || number(&plan.work.join(FORMAT)) == Some(plan.format) {
        return PutBack::Unneeded;
    }
    let Some(data) = plan.work.parent() else { return PutBack::Unneeded };
    let unasked = |_: &Path| Ok(u64::MAX);
    let backups = Backups::new(data, &unasked);
    let before = backups.list().into_iter().find(|backup| {
        backup.reason == Reason::Update && backup.version == plan.to && backup.made_ms >= plan.made_ms
    });
    let Some(before) = before else { return PutBack::Unneeded };
    let aside = unused(&plan.work, &plan.to);
    let put = set_aside(data, &aside)
        .map_err(Trouble::from)
        .and_then(|()| backups.ask_restore(&before.name))
        .and_then(|()| {
            std::fs::write(&asked, plan.made_ms.to_string()).map_err(|error| {
                let _ = backups.cancel_restore();
                Trouble::from(error)
            })
        });
    match put {
        Ok(()) => PutBack::Asked(aside),
        Err(trouble) => {
            log::error!("the data stays as the new version left it, {} is not restored: {trouble}", before.name);
            PutBack::Failed
        }
    }
}
