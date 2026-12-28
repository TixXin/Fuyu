use std::{
    fs::{File, TryLockError},
    io,
    path::{Path, PathBuf},
};

use super::{
    kept::restore,
    swap::{HEALTHY, PENDING, Plan, clear, note_failure},
};
use crate::{
    backup::{Backups, Reason, Trouble, files, scan},
    held,
};

pub const TRIES: &str = "tries";
pub const FORMAT: &str = "format";
pub const SHORT: &str = "no-backup";
pub(super) const ASKED: &str = "put-back";
const WATCHING: &str = "watching.lock";
const MOST_STARTS: u32 = 2;
const ASIDE: &str = "newer-data-";
const HALF: &str = "half-copied-data";

#[derive(Debug, PartialEq, Eq)]
pub enum Resume {
    Open,
    Stop,
    HandBack(Plan),
}

#[derive(Debug, PartialEq, Eq)]
pub enum TurnBack {
    Watched,
    HandBack(Plan),
    Alone,
}

fn lock_file(work: &Path) -> std::io::Result<File> {
    File::options().create(true).truncate(false).write(true).open(work.join(WATCHING))
}

pub(super) fn watch_over(work: &Path) -> Result<File, TryLockError> {
    let file = lock_file(work).map_err(TryLockError::Error)?;
    held::hold(&file)?;
    Ok(file)
}

pub fn pending(work: &Path) -> Option<Plan> {
    files::read(&work.join(PENDING)).ok().flatten()
}

pub fn waits_to_be_confirmed(work: &Path, version: &str) -> bool {
    pending(work).is_some_and(|plan| !plan.give_up && plan.to == version) && !work.join(HEALTHY).is_file()
}

pub fn confirm(work: &Path, version: &str) -> std::io::Result<()> {
    if !waits_to_be_confirmed(work, version) {
        return Ok(());
    }
    std::fs::write(work.join(HEALTHY), version)?;
    for left in [PENDING, TRIES, FORMAT, super::preflight::CHECKPOINT] {
        clear(&work.join(left))?;
    }
    Ok(())
}

fn number(at: &Path) -> Option<u32> {
    std::fs::read_to_string(at).ok()?.trim().parse().ok()
}

pub fn resume(work: &Path, version: &str, install: &Path, format: u32, process: u32) -> Resume {
    let plan = match files::read::<Plan>(&work.join(PENDING)) {
        Ok(Some(plan)) if plan.install == install => plan,
        Ok(_) => return Resume::Open,
        Err(error) => {
            log::error!("the update plan cannot be read: {error}");
            return Resume::Stop;
        }
    };
    let watching = watch_over(work);
    if let Err(error) = &watching {
        if !matches!(error, TryLockError::WouldBlock) || plan.give_up || plan.to != version {
            return Resume::Stop;
        }
    } else if pending(work).as_ref() != Some(&plan) {
        return Resume::Stop;
    }
    if plan.give_up {
        return give_up(work, plan, process);
    }
    if work.join(HEALTHY).is_file() {
        let _ = clear(&work.join(PENDING));
        return Resume::Open;
    }
    let is_new = plan.to == version;
    if is_new && std::fs::write(work.join(FORMAT), format.to_string()).is_err() {
        return if watching.is_err() { Resume::Stop } else { give_up(work, plan, process) };
    }
    if watching.is_err() {
        return Resume::Open;
    }
    if is_new {
        let starts = number(&work.join(TRIES)).unwrap_or(0) + 1;
        if std::fs::write(work.join(TRIES), starts.to_string()).is_err() || starts > MOST_STARTS {
            return give_up(work, plan, process);
        }
        return Resume::Open;
    }
    if plan.from == version {
        if cfg!(not(target_os = "macos")) && let Err(error) = restore(&plan) {
            log::error!("the interrupted update could not be rolled back: {error}");
            return Resume::Stop;
        }
        let data = put_data_back(&plan);
        if data != PutBack::Unneeded {
            note_failure(&plan, true, data);
        }
    }
    match clear(&work.join(PENDING)) {
        Ok(()) => Resume::Open,
        Err(error) => {
            log::error!("the rollback is still pending: {error}");
            Resume::Stop
        }
    }
}

fn give_up(work: &Path, mut plan: Plan, process: u32) -> Resume {
    (plan.give_up, plan.waits_for) = (true, process);
    match files::write(&work.join(PENDING), &plan) {
        Ok(()) => Resume::HandBack(plan),
        Err(_) => Resume::Stop,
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
    let name = match backups.list().into_iter().find(is_this_one) {
        Some(backup) => backup.name,
        None => backups.make(version, Reason::Update, None)?,
    };
    backups.verify_backup(&name)
}

pub fn turn_back(work: &Path, short: u64, process: u32) -> TurnBack {
    let _ = std::fs::write(work.join(SHORT), short.to_string());
    let _watching = match watch_over(work) {
        Ok(file) => file,
        Err(TryLockError::WouldBlock) => return TurnBack::Watched,
        Err(_) => return TurnBack::Alone,
    };
    match pending(work).map(|plan| give_up(work, plan, process)) {
        Some(Resume::HandBack(plan)) => TurnBack::HandBack(plan),
        _ => TurnBack::Alone,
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

fn set_aside(data: &Path, aside: &Path) -> io::Result<()> {
    let half = aside.with_file_name(HALF);
    clear(&half)?;
    let done = copy_all(data, &half).and_then(|()| std::fs::rename(&half, aside));
    if done.is_err() {
        drop_copy(&half);
    }
    done
}

fn drop_copy(copy: &Path) {
    if let Err(error) = clear(copy) {
        log::warn!("{} stays: {error}", copy.display());
    }
}

fn copy_all(data: &Path, into: &Path) -> io::Result<()> {
    files::folder(into)?;
    for path in scan::scan(data)?.files.into_keys() {
        let to = into.join(&path);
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
    Asked { aside: PathBuf, backup: String },
    Failed,
}

pub(super) fn put_data_back(plan: &Plan) -> PutBack {
    let asked = plan.work.join(ASKED);
    let is_done = std::fs::read_to_string(&asked).is_ok_and(|text| text.trim() == plan.made_ms.to_string());
    let never_started = !plan.work.join(FORMAT).exists() && !plan.work.join(TRIES).exists();
    if is_done || never_started {
        if never_started {
            let _ = clear(&plan.work.join(super::preflight::CHECKPOINT));
        }
        return PutBack::Unneeded;
    }
    let saved = match super::preflight::saved(plan) {
        Ok(saved) => saved,
        Err(error) => {
            log::error!("cannot identify the pre-install backup: {error}");
            return PutBack::Failed;
        }
    };
    if saved.is_none() && number(&plan.work.join(FORMAT)) == Some(plan.format) {
        return PutBack::Unneeded;
    }
    let Some(data) = plan.work.parent() else { return PutBack::Unneeded };
    let unasked = |_: &Path| Ok(u64::MAX);
    let backups = Backups::new(data, &unasked);
    let before = backups.list().into_iter().find(|backup| {
        backup.reason == Reason::Update && backup.version == plan.to
            && saved.as_ref().map_or(backup.made_ms >= plan.made_ms, |name| name == &backup.name)
    });
    let Some(before) = before else {
        return if saved.is_some() { PutBack::Failed } else { PutBack::Unneeded };
    };
    if saved.is_some() && backups.verify_backup(&before.name).is_err() {
        return PutBack::Failed;
    }
    let aside = unused(&plan.work, &plan.to);
    let put = set_aside(data, &aside)
        .map_err(Trouble::from)
        .and_then(|()| {
            let asks = backups.ask_restore(&before.name);
            let noted = asks.and_then(|()| std::fs::write(&asked, plan.made_ms.to_string()).map_err(Trouble::from));
            noted.inspect_err(|_| match backups.cancel_restore() {
                Ok(()) => drop_copy(&aside),
                Err(error) => log::warn!("{} stays, the restore may still happen: {error}", aside.display()),
            })
        });
    match put {
        Ok(()) => {
            let _ = clear(&plan.work.join(super::preflight::CHECKPOINT));
            PutBack::Asked { aside, backup: before.name }
        }
        Err(trouble) => {
            log::error!("the data stays as the new version left it, {} is not restored: {trouble}", before.name);
            PutBack::Failed
        }
    }
}
