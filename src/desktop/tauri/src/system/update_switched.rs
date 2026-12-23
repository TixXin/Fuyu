use std::path::Path;

use fuyu_kernel::system::update::{
    prefs::{UPDATE_CHANNEL_KEY, UPDATE_PREFERENCES_KEY},
    switched::{self, Switched},
};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::update_channel::keep_channel_in;
use crate::user_error::UserError;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EarlierChoice {
    channel: Option<String>,
    skipped_version: Option<String>,
}

fn switch(home: &Path, mut choice: Switched) -> Result<(), String> {
    choice.background = crate::settings_file::read_key_in(home, UPDATE_CHANNEL_KEY).ok().flatten();
    choice.checked_at.push(switched::last_checked_at(home));
    let to_stable = choice.to_stable;
    switched::save(home, &choice)?;
    if to_stable {
        keep_channel_in(home, Some("stable".into()))?;
    }
    Ok(())
}

fn put_back(home: &Path, app: Option<&AppHandle>, choice: &Switched) {
    let channel = if choice.to_stable { keep_channel_in(home, choice.background.clone()).map(|_| ()) } else { Ok(()) };
    let skipped = crate::settings_file::patch_json_key_in(home, app, UPDATE_PREFERENCES_KEY, |prefs| {
        prefs.insert("skippedVersion".into(), choice.skipped_version.clone().into());
    });
    for error in [channel, skipped].into_iter().filter_map(Result::err) {
        eprintln!("could not put the update settings back after going back a version failed: {error}");
    }
}

fn undo(home: &Path, app: Option<&AppHandle>) {
    let Some(choice) = switched::load(home).filter(|choice| !choice.undone) else { return };
    put_back(home, app, &choice);
    if let Err(error) = switched::save(home, &Switched { undone: true, ..choice }) {
        eprintln!("could not note that the update settings were put back: {error}");
    }
}

fn settle(home: &Path, app: Option<&AppHandle>, running: &str) {
    let Some(choice) = switched::load(home).filter(|choice| !choice.undone || choice.from_version != running) else { return };
    if choice.is_unfinished(running, switched::last_checked_at(home)) {
        undo(home, app);
    } else {
        switched::forget(home);
    }
}

fn take(home: &Path, app: Option<&AppHandle>, asked_here: bool) -> Option<EarlierChoice> {
    if asked_here {
        undo(home, app);
    }
    let Switched { channel, skipped_version, .. } = switched::load(home).filter(|choice| choice.undone)?;
    switched::forget(home);
    Some(EarlierChoice { channel, skipped_version })
}

pub(super) fn settle_at_startup(app: &AppHandle, home: &Path) {
    settle(home, Some(app), &app.package_info().version.to_string());
}

pub(super) fn install_failed(app: &AppHandle, home: &Path) {
    undo(home, Some(app));
}

async fn at_home<T: Send + 'static>(app: AppHandle, work: impl FnOnce(&Path, &AppHandle) -> Result<T, String> + Send + 'static) -> Result<T, UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
        work(&home, &app)
    })
    .await
    .map_err(|error| UserError::from(error.to_string()))?
    .map_err(UserError::from)
}

#[tauri::command]
pub async fn updater_rollback_switch(
    app: AppHandle,
    skipped_version: Option<String>,
    channel: Option<String>,
    checked_at: Option<i64>,
    to_stable: bool,
) -> Result<(), UserError> {
    at_home(app, move |home, app| {
        let from_version = app.package_info().version.to_string();
        switch(home, Switched { from_version, skipped_version, channel, to_stable, checked_at: vec![checked_at], ..Switched::default() })
    })
    .await
}

#[tauri::command]
pub async fn updater_rollback_undo(app: AppHandle, asked_here: bool) -> Result<Option<EarlierChoice>, UserError> {
    at_home(app, move |home, app| Ok(take(home, Some(app), asked_here))).await
}

#[cfg(test)]
#[path = "update_switched_tests.rs"]
mod tests;
