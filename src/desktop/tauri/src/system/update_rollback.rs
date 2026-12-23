use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use semver::Version;
use tauri::{AppHandle, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_updater::{Update, UpdaterExt};

use super::download_mirrors::{self, CONNECT_TIMEOUT, READ_TIMEOUT};
use super::update_channel::{
    configured_endpoints, download, join_error, restart_after_install, Purpose, CHECK_TIMEOUT, DOWNLOAD_TIMEOUT,
};
use super::update_runtime::{change, Stage};
use crate::user_error::UserError;
use fuyu_kernel::system::update::rollback::{rollback_endpoints, unavailable_target, validate_rollback_target};

async fn fetch_target(app: &AppHandle, target: &Version) -> Result<Option<Update>, UserError> {
    let configured = configured_endpoints(app).map_err(UserError::from)?;
    let endpoints = rollback_endpoints(&configured, target, &download_mirrors::current_settings()).map_err(UserError::from)?;
    let wanted = target.clone();
    let mut builder = app
        .updater_builder()
        .endpoints(endpoints)
        .map_err(|error| UserError::from(error.to_string()))?
        .timeout(CHECK_TIMEOUT)
        .configure_client(|client| client.connect_timeout(CONNECT_TIMEOUT).read_timeout(READ_TIMEOUT))
        .version_comparator(move |_current, remote| remote.version == wanted);
    if let Some(proxy) = super::updater::proxy_url()? {
        builder = builder.proxy(proxy);
    }
    let updater = builder.build().map_err(|error| UserError::from(error.to_string()))?;
    match updater.check().await {
        Ok(found) => Ok(found),
        Err(tauri_plugin_updater::Error::TargetNotFound(_) | tauri_plugin_updater::Error::ReleaseNotFound) => {
            Err(unavailable_target(&target.to_string()))
        }
        Err(error) => Err(UserError::from(error.to_string())),
    }
}

#[tauri::command]
pub async fn updater_rollback_prepare(app: AppHandle, target_version: String) -> Result<(), UserError> {
    super::updater::refuse_portable()?;
    if !super::updater::updater_configured(app.clone()) {
        return Err(unavailable_target(&target_version));
    }
    let current = app.package_info().version.to_string();
    let target = validate_rollback_target(&current, &target_version)?;
    let normalized = target.to_string();
    change(&app, |runtime| runtime.begin_rollback_prepare(&normalized))?;
    let task_app = app.clone();
    let result = tauri::async_runtime::spawn(async move {
        let fetched = fetch_target(&task_app, &target).await;
        let mut update = match fetched {
            Ok(Some(update)) => update,
            Ok(None) => {
                let error = unavailable_target(&normalized);
                let _ = change(&task_app, |runtime| {
                    runtime.fail(&error.to_string(), false);
                    Ok(())
                });
                return Err(error);
            }
            Err(error) => {
                let _ = change(&task_app, |runtime| {
                    runtime.fail(&error.to_string(), false);
                    Ok(())
                });
                return Err(error);
            }
        };
        update.timeout = Some(DOWNLOAD_TIMEOUT);
        match download(&task_app, &mut update, None, Purpose::Rollback).await {
            Ok(staged) => change(&task_app, |runtime| {
                runtime.finish_rollback_prepare(update, staged);
                Ok(())
            }),
            Err(error) => {
                let _ = change(&task_app, |runtime| {
                    runtime.fail(&error.to_string(), false);
                    Ok(())
                });
                Err(error)
            }
        }
    })
    .await;
    result.unwrap_or_else(|error| Err(join_error(&app, error)))
}

#[tauri::command]
pub async fn updater_rollback_install(app: AppHandle, window: WebviewWindow, expected_version: String) -> Result<(), UserError> {
    super::updater::refuse_portable()?;
    let (update, staged) = change(&app, |runtime| runtime.begin_rollback_install(&expected_version))?;
    let task_app = app.clone();
    let asked_in = window.label().to_owned();
    let asking_window_closed = Arc::new(AtomicBool::new(false));
    let closed = Arc::clone(&asking_window_closed);
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            closed.store(true, Ordering::SeqCst);
        }
    });
    let result = tauri::async_runtime::spawn(async move {
        let install_result = staged
            .read_verified()
            .and_then(|bytes| update.install(bytes).map_err(|error| error.to_string()));
        drop(staged);
        if install_result.is_err() {
            let closed = asking_window_closed.load(Ordering::SeqCst) || task_app.get_webview_window(&asked_in).is_none();
            super::update_backup::rollback_failed(&task_app, closed, &update.version);
        }
        change(&task_app, |runtime| {
            match &install_result {
                Ok(()) => runtime.snapshot.stage = Stage::Done,
                Err(error) => runtime.fail(error, false),
            }
            Ok(())
        })?;
        if install_result.is_ok() {
            restart_after_install(&task_app);
        }
        install_result.map_err(UserError::from)
    })
    .await;
    result.unwrap_or_else(|error| Err(join_error(&app, error)))
}
