mod put_back_reminder;
pub mod restore;
pub mod rollback;
pub mod store;

use std::path::Path;

use fuyu_base::user_error::UserError;

use crate::settings_file::newer_values::{self, PutBack};

pub use put_back_reminder::put_back_reminder;
pub use restore::RestoreFailure;
pub use rollback::{startup_reminder, AtStartup, Rollback, RollbackState};
pub use store::{BackupList, BackupSummary};

pub const SYNC: &str = "sync";

pub fn create(
    home: &Path,
    from_version: &str,
    to_version: &str,
    snapshot: &str,
    keep_id: Option<&str>,
    settle_clipboard: impl FnOnce(),
) -> Result<BackupSummary, UserError> {
    settle_clipboard();
    let now = chrono::Local::now();
    let stamp = now.format("%Y%m%d-%H%M%S").to_string();
    store::create(
        home,
        &store::Request { from_version, to_version, snapshot, now_millis: now.timestamp_millis(), stamp: &stamp, keep_id },
    )
}

pub fn create_from_settings_file(
    home: &Path,
    from_version: &str,
    to_version: &str,
    settle_clipboard: impl FnOnce(),
) -> Result<BackupSummary, UserError> {
    let keys = std::fs::read_to_string(home.join(crate::settings_file::FILE_NAME))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|file| file.get("keys").cloned())
        .unwrap_or_else(|| serde_json::json!({}));
    create(home, from_version, to_version, &keys.to_string(), None, settle_clipboard)
}

pub fn create_before_sync(home: &Path, app_version: &str, settle_clipboard: impl FnOnce()) -> Result<(), String> {
    create_from_settings_file(home, app_version, SYNC, settle_clipboard)
        .map(|_| ())
        .map_err(|error| format!("Could not back up before the first sync: {error}"))
}

pub fn apply_pending_restore(home: &Path, running_version: &str) -> AtStartup {
    let outcome = rollback::apply_at_startup(home, running_version);
    match &outcome {
        AtStartup::Nothing => {}
        AtStartup::Restored(id) => eprintln!("restored the files of backup {id}"),
        AtStartup::RollbackUnfinished(version) => eprintln!("still on {running_version}, not {version}: the old backup was not restored"),
        AtStartup::Failed(error) => eprintln!("could not restore the backup: {error}"),
    }
    outcome
}

pub fn page_not_put_back(home: &Path) {
    let locale = crate::settings::try_global().map(|hub| hub.locale()).unwrap_or_default();
    if let Some(reminder) = rollback::page_not_put_back(home, locale) {
        crate::outlet::push(reminder);
    }
}

pub fn put_back_newer_values(home: &Path, app_data: &Path) -> PutBack {
    newer_values::put_back(home, app_data).unwrap_or_else(|error| {
        eprintln!("could not put back the settings an older version dropped, trying again at the next start: {error}");
        PutBack::default()
    })
}

#[cfg(test)]
mod rollback_tests;
#[cfg(test)]
mod tests;
