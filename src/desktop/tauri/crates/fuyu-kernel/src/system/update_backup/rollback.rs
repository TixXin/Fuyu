use std::{collections::BTreeMap, fs, path::Path};

use fuyu_base::{fs_write, user_error::UserError};
use semver::Version;
use serde::{Deserialize, Serialize};

use super::store::{self, BACKUP_DIR};
use crate::{
    locale::Locale,
    reminders::{Reminder, ReminderIcon},
};

const UNFINISHED: &str = "rollback-unfinished.json";
const PAGE: &str = "rollback-local-storage.json";
const NOTE_LIFETIME_MS: u64 = 24 * 60 * 60 * 1_000;
const REMINDER_SOURCE: &str = "updater";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rollback {
    #[serde(default)]
    pub from_version: String,
    pub to_version: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Note {
    #[serde(default)]
    prepared_at: Option<i64>,
    #[serde(flatten)]
    rollback: Rollback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtStartup {
    Nothing,
    Restored(String),
    RollbackUnfinished(String),
    Failed(String),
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
}

pub fn prepare(home: &Path, id: &str, rollback: &Rollback, local_storage: &str) -> Result<BTreeMap<String, String>, UserError> {
    let page = serde_json::to_vec(&store::snapshot_keys(local_storage)?).map_err(store::failed)?;
    fs_write::replace_file(&home.join(BACKUP_DIR).join(PAGE), &page).map_err(store::failed)?;
    let keys = store::prepare(home, id, Some(rollback))?;
    if let Err(error) = fs_write::remove_file(&home.join(BACKUP_DIR).join(UNFINISHED)) {
        eprintln!("could not forget the earlier unfinished rollback: {error}");
    }
    Ok(keys)
}

pub fn give_up(home: &Path) -> Option<String> {
    let rollback = store::pending_rollback(home)?;
    if let Err(error) = store::rename_marker(home, UNFINISHED) {
        eprintln!("could not turn the restore marker into a note: {error}");
        note_unfinished(home, &rollback);
        store::drop_marker(home);
    }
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
    if let Some(rollback) = store::pending_rollback(home).filter(|rollback| !same_version(&rollback.to_version, running)) {
        give_up(home);
        return AtStartup::RollbackUnfinished(rollback.to_version);
    }
    forget_outdated_note(home, running);
    match store::apply_pending(home) {
        Ok(Some(id)) => {
            let _ = fs_write::remove_file(&home.join(BACKUP_DIR).join(PAGE));
            AtStartup::Restored(id)
        }
        Ok(None) => AtStartup::Nothing,
        Err(error) => AtStartup::Failed(error),
    }
}

fn note_unfinished(home: &Path, rollback: &Rollback) {
    let note = Note { prepared_at: Some(chrono::Utc::now().timestamp_millis()), rollback: rollback.clone() };
    let noted = serde_json::to_vec(&note)
        .map_err(|error| error.to_string())
        .and_then(|text| fs_write::replace_file(&home.join(BACKUP_DIR).join(UNFINISHED), &text).map_err(|error| error.to_string()));
    if let Err(error) = noted {
        eprintln!("could not note the unfinished rollback: {error}");
    }
}

fn note(home: &Path) -> Option<Note> {
    let text = fs::read_to_string(home.join(BACKUP_DIR).join(UNFINISHED)).ok()?;
    serde_json::from_str(&text).ok()
}

fn forget_outdated_note(home: &Path, running: &str) {
    let now = chrono::Utc::now().timestamp_millis();
    let outdated = |note: Note| {
        !same_version(&note.rollback.from_version, running) || note.prepared_at.is_none_or(|at| now.abs_diff(at) > NOTE_LIFETIME_MS)
    };
    if !note(home).is_some_and(outdated) {
        return;
    }
    for name in [UNFINISHED, PAGE] {
        if let Err(error) = fs_write::remove_file(&home.join(BACKUP_DIR).join(name)) {
            eprintln!("could not forget the outdated rollback in {name}: {error}");
        }
    }
}

fn unfinished(home: &Path) -> Option<UnfinishedRollback> {
    let Note { rollback, .. } = note(home)?;
    let local_storage = fs::read_to_string(home.join(BACKUP_DIR).join(PAGE)).ok().and_then(|page| serde_json::from_str(&page).ok());
    Some(UnfinishedRollback { to_version: rollback.to_version, local_storage })
}

pub fn state(home: &Path) -> RollbackState {
    let unfinished = unfinished(home);
    RollbackState { pending: unfinished.is_none() && store::pending_rollback(home).is_some(), unfinished }
}

pub fn startup_reminder(outcome: &AtStartup, locale: Locale) -> Option<Reminder> {
    let (id, title, detail) = match (outcome, locale) {
        (AtStartup::Nothing | AtStartup::Restored(_), _) => return None,
        (AtStartup::RollbackUnfinished(version), Locale::Chinese) => (
            "update:rollback-unfinished",
            format!("没有回退到 {version}"),
            "安装没有完成，还是原来的版本。数据没有换成旧备份。",
        ),
        (AtStartup::RollbackUnfinished(version), Locale::English) => (
            "update:rollback-unfinished",
            format!("Did not go back to {version}"),
            "The install didn't finish, so the version is unchanged. Your data was not replaced by the old backup.",
        ),
        (AtStartup::Failed(_), Locale::Chinese) => (
            "update:restore-failed",
            "备份没有恢复完".to_owned(),
            "有的数据可能还没换回来。可以在「设置 → 通用 → 升级前的备份」里再恢复一次。",
        ),
        (AtStartup::Failed(_), Locale::English) => (
            "update:restore-failed",
            "The backup was not fully restored".to_owned(),
            "Some data may not be back yet. You can restore it again in Settings → General → Backups before updates.",
        ),
    };
    Some(Reminder {
        id: id.to_owned(),
        source: REMINDER_SOURCE.to_owned(),
        icon: ReminderIcon::Bell,
        title,
        detail: Some(detail.to_owned()),
        snoozable: false,
        completable: true,
        owner_snoozes: false,
    })
}
