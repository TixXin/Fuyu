use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use semver::Version;
use tauri::{AppHandle, Manager, Url, WebviewWindow, WindowEvent};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};

use super::download_mirrors::{self, CONNECT_TIMEOUT, READ_TIMEOUT};
use super::update_channel::{
    configured_endpoints, download, join_error, restart_after_install, Purpose, CHECK_TIMEOUT, DOWNLOAD_TIMEOUT,
};
use super::update_runtime::{change, Stage};
use crate::user_error::UserError;
use fuyu_kernel::system::update::rollback::{
    first_manifest, rollback_endpoints, unavailable_target, validate_rollback_target, ManifestAnswer,
};

async fn manifest_from(app: &AppHandle, endpoint: Url, target: Version, proxy: Option<Url>) -> tauri_plugin_updater::Result<Option<Update>> {
    let mut builder = app
        .updater_builder()
        .endpoints(vec![endpoint])?
        .timeout(CHECK_TIMEOUT)
        .configure_client(|client| client.connect_timeout(CONNECT_TIMEOUT).read_timeout(READ_TIMEOUT))
        .version_comparator(move |_current, remote| remote.version == target);
    if let Some(proxy) = proxy {
        builder = builder.proxy(proxy);
    }
    builder.build()?.check().await
}

async fn fetch_target(app: &AppHandle, target: &Version) -> Result<Update, UserError> {
    let configured = configured_endpoints(app).map_err(UserError::from)?;
    let endpoints = rollback_endpoints(&configured, target, &download_mirrors::current_settings()).map_err(UserError::from)?;
    let proxy = super::updater::proxy_url()?;
    first_manifest(endpoints, target, |endpoint| {
        let asked = manifest_from(app, endpoint, target.clone(), proxy.clone());
        async move {
            match asked.await {
                Ok(Some(update)) => ManifestAnswer::Found(update),
                Ok(None)
                | Err(UpdaterError::TargetNotFound(_) | UpdaterError::TargetsNotFound(_) | UpdaterError::ReleaseNotFound) => {
                    ManifestAnswer::Missing
                }
                Err(error) => ManifestAnswer::Failed(error.to_string()),
            }
        }
    })
    .await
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
            Ok(update) => update,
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
            .and_then(|bytes| {
                crate::recording::stop_before_update(&task_app);
                update.install(bytes).map_err(|error| error.to_string())
            });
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
