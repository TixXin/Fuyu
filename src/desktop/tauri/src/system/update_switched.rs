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

fn skip_version(home: &Path, app: Option<&AppHandle>, version: Option<&str>) -> Result<(), String> {
    crate::settings_file::patch_json_key_in(home, app, UPDATE_PREFERENCES_KEY, |prefs| {
        prefs.insert("skippedVersion".into(), version.into());
    })
}

fn switch(home: &Path, app: Option<&AppHandle>, mut choice: Switched) -> Result<(), String> {
    choice.background = crate::settings_file::read_key_in(home, UPDATE_CHANNEL_KEY).ok().flatten();
    choice.checked_at.extend(switched::last_checked_at(home));
    switched::begin(home, &choice)?;
    let channel = if choice.to_stable { keep_channel_in(home, Some("stable".into())).map(|_| ()) } else { Ok(()) };
    for error in [channel, skip_version(home, app, Some(&choice.from_version))].into_iter().filter_map(Result::err) {
        eprintln!("could not change the update settings for the older version: {error}");
    }
    Ok(())
}

fn put_back(home: &Path, app: Option<&AppHandle>) -> Option<EarlierChoice> {
    let Switched { channel, skipped_version, background, to_stable, .. } = switched::failed(home)?;
    let kept = if to_stable { keep_channel_in(home, background).map(|_| ()) } else { Ok(()) };
    if let Err(error) = kept.and_then(|()| skip_version(home, app, skipped_version.as_deref())) {
        eprintln!("could not put the update settings back yet: {error}");
        return None;
    }
    Some(EarlierChoice { channel, skipped_version })
}

pub(super) fn settle_at_startup(app: &AppHandle, home: &Path) {
    switched::judge(home, &app.package_info().version.to_string());
    put_back(home, Some(app));
}

pub(super) fn install_failed(app: &AppHandle, home: &Path) {
    switched::fail(home);
    put_back(home, Some(app));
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
        switch(home, Some(app), Switched { from_version, skipped_version, channel, to_stable, checked_at: vec![checked_at], ..Switched::default() })
    })
    .await
}

#[tauri::command]
pub async fn updater_rollback_undo(app: AppHandle, asked_here: bool) -> Result<Option<EarlierChoice>, UserError> {
    at_home(app, move |home, app| {
        if asked_here {
            switched::fail(home);
        }
        Ok(put_back(home, Some(app)))
    })
    .await
}

#[tauri::command]
pub async fn updater_rollback_undone(app: AppHandle) -> Result<(), UserError> {
    at_home(app, |home, _| {
        switched::forget_failed(home);
        Ok(())
    })
    .await
}

#[cfg(test)]
#[path = "update_switched_tests.rs"]
mod tests;
