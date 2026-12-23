mod put_back_reminder;
pub mod restore;
pub mod rollback;
pub mod store;

use std::path::Path;

use fuyu_base::{fs_write, user_error::UserError};

use crate::{
    settings::keys_of_settings_file,
    settings_file::newer_values::{self, PutBack},
};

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
    create_leaving_out(home, from_version, to_version, snapshot, keep_id, settle_clipboard, &[])
}

fn create_leaving_out(
    home: &Path,
    from_version: &str,
    to_version: &str,
    snapshot: &str,
    keep_id: Option<&str>,
    settle_clipboard: impl FnOnce(),
    left_out: &[&str],
) -> Result<BackupSummary, UserError> {
    settle_clipboard();
    let now = chrono::Local::now();
    let stamp = now.format("%Y%m%d-%H%M%S").to_string();
    store::create_leaving_out(
        home,
        &store::Request { from_version, to_version, snapshot, now_millis: now.timestamp_millis(), stamp: &stamp, keep_id },
        left_out,
    )
}

pub fn create_from_settings_file(
    home: &Path,
    from_version: &str,
    to_version: &str,
    settle_clipboard: impl FnOnce(),
) -> Result<BackupSummary, UserError> {
    let text = fs_write::read_if_there(&home.join(store::SETTINGS_FILE)).map_err(store::failed)?;
    let keys = text.and_then(|text| keys_of_settings_file(text.trim_start_matches('\u{feff}'))).filter(|keys| !keys.is_empty());
    let left_out: &[&str] = if keys.is_some() { &[] } else { &[store::SETTINGS_FILE, store::SETTINGS_TIMES] };
    let snapshot = serde_json::Value::Object(keys.unwrap_or_default()).to_string();
    create_leaving_out(home, from_version, to_version, &snapshot, None, settle_clipboard, left_out)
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

pub fn put_back_newer_values(home: &Path, app_data: &Path) {
    if let Err(error) = newer_values::put_back(home, app_data) {
        eprintln!("could not put back the settings an older version dropped, trying again at the next start: {error}");
    }
}

pub fn confirm_put_back(home: &Path) {
    let stayed = newer_values::confirm(home).unwrap_or_else(|error| {
        eprintln!("could not check the settings put back at startup, trying again when the next window opens: {error}");
        PutBack::default()
    });
    let locale = crate::settings::try_global().map(|hub| hub.locale()).unwrap_or_default();
    if let Some(reminder) = put_back_reminder(&stayed, locale) {
        crate::outlet::push(reminder);
    }
}

#[cfg(test)]
mod rollback_tests;
#[cfg(test)]
mod tests;
