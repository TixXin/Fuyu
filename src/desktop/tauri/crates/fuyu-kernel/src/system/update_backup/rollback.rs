use std::{collections::BTreeMap, path::Path};

use fuyu_base::{fs_write, user_error::UserError};
use semver::Version;
use serde::{Deserialize, Serialize};

use super::{
    restore::{self, RestoreFailure},
    store::{self, Asked, Pending, BACKUP_DIR, OUTDATED, PAGE, PUT_IN_PLACE, UNFINISHED},
};
use crate::{
    locale::Locale,
    reminders::{Reminder, ReminderIcon},
};

const NOTE_LIFETIME_MS: u64 = 24 * 60 * 60 * 1_000;
const NAMED_FILES: usize = 3;
const REMINDER_SOURCE: &str = "updater";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rollback {
    #[serde(default)]
    pub from_version: String,
    pub to_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtStartup {
    Nothing,
    Restored(String),
    RollbackUnfinished(String),
    Failed(RestoreFailure),
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackState {
    pub pending: bool,
    pub unfinished: Option<UnfinishedRollback>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnfinishedRollback {
    pub to_version: String,
    pub local_storage: Option<BTreeMap<String, String>>,
    pub outdated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub put_in_place: Option<BTreeMap<String, String>>,
}

pub fn prepare(home: &Path, id: &str, rollback: &Rollback, local_storage: &str) -> Result<BTreeMap<String, String>, UserError> {
    let asked = Asked { from_version: &rollback.from_version, to_version: Some(&rollback.to_version), page: Some(local_storage) };
    store::prepare(home, id, &asked, &fs_write::write_one_of_many)
}

pub fn prepare_restore(home: &Path, id: &str, from_version: &str, local_storage: Option<&str>) -> Result<BTreeMap<String, String>, UserError> {
    let asked = Asked { from_version, to_version: None, page: local_storage };
    store::prepare(home, id, &asked, &fs_write::write_one_of_many)
}

pub fn give_up(home: &Path) -> Option<String> {
    let rollback = store::pending_rollback(home).ok().flatten()?;
    store::turn_marker_into_note(home);
    restore::clear(home);
    Some(rollback.to_version)
}

fn parsed(version: &str) -> Option<Version> {
    let version = version.trim();
    Version::parse(version.strip_prefix('v').unwrap_or(version)).ok()
}

fn same_version(left: &str, right: &str) -> bool {
    match (parsed(left), parsed(right)) {
        (Some(left), Some(right)) => left == right,
        _ => left.trim() == right.trim(),
    }
}

pub fn apply_at_startup(home: &Path, running: &str) -> AtStartup {
    let pending = match store::pending_rollback(home) {
        Ok(pending) => pending,
        Err(error) => return AtStartup::Failed(store::give_up_unread(home, &error)),
    };
    if let Some(rollback) = pending.filter(|rollback| !same_version(&rollback.to_version, running)) {
        give_up(home);
        return AtStartup::RollbackUnfinished(rollback.to_version);
    }
    set_outdated_note_aside(home, running);
    match store::apply_pending(home) {
        Ok(Some(id)) => AtStartup::Restored(id),
        Ok(None) => AtStartup::Nothing,
        Err(error) => AtStartup::Failed(error),
    }
}

fn note(home: &Path, name: &str) -> Option<Pending> {
    kept(home, name)
}

fn kept<T: serde::de::DeserializeOwned>(home: &Path, name: &str) -> Option<T> {
    let text = fs_write::read_if_there(&home.join(BACKUP_DIR).join(name)).unwrap_or_else(|error| {
        eprintln!("could not read {name}: {error}");
        None
    });
    serde_json::from_str(&text?).ok()
}

fn set_outdated_note_aside(home: &Path, running: &str) {
    let now = chrono::Utc::now().timestamp_millis();
    let outdated = |note: Pending| {
        let same = note.from_version.is_some_and(|from| same_version(&from, running));
        !same || note.prepared_at.is_none_or(|at| now.abs_diff(at) > NOTE_LIFETIME_MS)
    };
    if !note(home, UNFINISHED).is_some_and(outdated) {
        return;
    }
    let root = home.join(BACKUP_DIR);
    if let Err(error) = fs_write::rename_file(&root.join(UNFINISHED), &root.join(OUTDATED)) {
        eprintln!("could not set the outdated note of a rollback or restore aside: {error}");
    }
}

fn unfinished(home: &Path, name: &str) -> Option<UnfinishedRollback> {
    let outdated = name == OUTDATED;
    let Pending { id, to_version, .. } = note(home, name)?;
    let put_in_place = if outdated { kept(home, PUT_IN_PLACE).or_else(|| store::page_of(home, &id)) } else { None };
    Some(UnfinishedRollback { to_version: to_version.unwrap_or(id), local_storage: kept(home, PAGE), outdated, put_in_place })
}

pub fn state(home: &Path) -> RollbackState {
    let unfinished = unfinished(home, UNFINISHED).or_else(|| unfinished(home, OUTDATED));
    RollbackState { pending: unfinished.is_none() && store::is_waiting(home), unfinished }
}

pub fn page_not_put_back(home: &Path, locale: Locale) -> Option<Reminder> {
    let left = note(home, UNFINISHED).or_else(|| note(home, OUTDATED))?;
    for name in [UNFINISHED, OUTDATED] {
        if let Err(error) = fs_write::remove_file(&home.join(BACKUP_DIR).join(name)) {
            eprintln!("could not forget {name}: {error}");
        }
    }
    let (title, detail) = match (left.to_version, locale) {
        (Some(version), Locale::Chinese) => (
            format!("上次没有回退到 {version}，部分界面数据没有换回"),
            "每日小组件、快捷启动这类数据后来可能改过，或原来那份读不出，所以没有动。要找回回退前的，可以在「设置 → 通用 → 升级前的备份」里恢复。",
        ),
        (Some(version), Locale::English) => (
            format!("Going back to {version} did not finish, and some data was not put back"),
            "Data such as daily widgets and quick launch may have changed since, or the kept copy could not be read, so it was left alone. To get back what you had, use Settings → General → Backups before updates.",
        ),
        (None, Locale::Chinese) => (
            "上次的备份没有恢复成，部分界面数据没有换回".to_owned(),
            "每日小组件、快捷启动这类数据后来可能改过，或原来那份读不出，所以没有动。需要的话，可以在「设置 → 通用 → 升级前的备份」里再恢复一次。",
        ),
        (None, Locale::English) => (
            "The backup was not restored, and some data was not put back".to_owned(),
            "Data such as daily widgets and quick launch may have changed since, or the kept copy could not be read, so it was left alone. You can restore the backup again in Settings → General → Backups before updates.",
        ),
    };
    Some(reminder("update:page-not-put-back", title, detail.to_owned()))
}

fn reminder(id: &str, title: String, detail: String) -> Reminder {
    Reminder {
        id: id.to_owned(),
        source: REMINDER_SOURCE.to_owned(),
        icon: ReminderIcon::Bell,
        title,
        detail: Some(detail),
        snoozable: false,
        completable: true,
        owner_snoozes: false,
    }
}

pub fn startup_reminder(outcome: &AtStartup, locale: Locale) -> Option<Reminder> {
    let (id, title, detail) = match (outcome, locale) {
        (AtStartup::Nothing | AtStartup::Restored(_), _) => return None,
        (AtStartup::RollbackUnfinished(version), Locale::Chinese) => (
            "update:rollback-unfinished",
            format!("没有回退到 {version}"),
            "安装没有完成，还是原来的版本。数据没有换成旧备份。".to_owned(),
        ),
        (AtStartup::RollbackUnfinished(version), Locale::English) => (
            "update:rollback-unfinished",
            format!("Did not go back to {version}"),
            "The install didn't finish, so the version is unchanged. Your data was not replaced by the old backup.".to_owned(),
        ),
        (AtStartup::Failed(failure), locale) => failed_restore(failure, locale),
    };
    Some(reminder(id, title, detail))
}

fn failed_restore(failure: &RestoreFailure, locale: Locale) -> (&'static str, String, String) {
    let (title, detail) = match (failure, locale) {
        (RestoreFailure::NoRoom { megabytes }, Locale::Chinese) => (
            "磁盘空间不够，没有恢复备份",
            format!("大约要 {megabytes} MB 空闲空间。数据文件都没有动过，腾出空间后可以在「设置 → 通用 → 升级前的备份」里再恢复一次。"),
        ),
        (RestoreFailure::NoRoom { megabytes }, Locale::English) => (
            "Not enough disk space to restore the backup",
            format!("It needs about {megabytes} MB of free space. No data file was changed. Free up some space, then restore it again in Settings → General → Backups before updates."),
        ),
        (RestoreFailure::Incomplete(files), Locale::Chinese) => (
            "备份没有恢复完",
            format!("没换成：{}。可能正被别的程序占用，或没有权限改动。可以在「设置 → 通用 → 升级前的备份」里再恢复一次。", some_of(files, "、", |more| format!(" 等 {more} 个"))),
        ),
        (RestoreFailure::Incomplete(files), Locale::English) => (
            "The backup was not fully restored",
            format!("Not replaced: {}. Another program may be using them, or they can't be changed. You can restore the backup again in Settings → General → Backups before updates.", some_of(files, ", ", |all| format!(" and others, {all} in all"))),
        ),
        (RestoreFailure::Unusable(_), Locale::Chinese) => (
            "没有恢复备份",
            "这份备份已经损坏或不在了，数据文件都没有动过。可以在「设置 → 通用 → 升级前的备份」里换一份。".to_owned(),
        ),
        (RestoreFailure::Unusable(_), Locale::English) => (
            "The backup was not restored",
            "It is damaged or no longer there. No data file was changed. You can choose another one in Settings → General → Backups before updates.".to_owned(),
        ),
        (RestoreFailure::Stopped(_), Locale::Chinese) => (
            "备份没有恢复完",
            "有的数据可能还没换回来。可以在「设置 → 通用 → 升级前的备份」里再恢复一次。".to_owned(),
        ),
        (RestoreFailure::Stopped(_), Locale::English) => (
            "The backup was not fully restored",
            "Some data may not be back yet. You can restore it again in Settings → General → Backups before updates.".to_owned(),
        ),
    };
    ("update:restore-failed", title.to_owned(), detail)
}

fn some_of(files: &[String], separator: &str, all: impl FnOnce(usize) -> String) -> String {
    let named = files.iter().take(NAMED_FILES).map(String::as_str).collect::<Vec<_>>().join(separator);
    if files.len() > NAMED_FILES { named + &all(files.len()) } else { named }
}
