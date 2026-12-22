use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use super::download_mirrors::{self, Exhausted, FailureKind, CONNECT_TIMEOUT, READ_TIMEOUT};
use super::update_runtime::{change, Stage};
use crate::user_error::UserError;
use fuyu_kernel::system::update::{
    channel::{channel_endpoints, pick_newest, source_groups},
    policy::{is_newer, manifest_endpoints, offered_on_channel},
    prefs::{normalize_update_channel, UPDATE_CHANNEL_KEY},
    staged::{download_to_disk, DownloadRequest, StageError, StagedPackage, MAX_PACKAGE_BYTES},
};

use serde::Serialize;
use tauri::{ipc::Channel, AppHandle, Manager, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

pub(super) const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
pub(super) const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Purpose {
    Upgrade,
    Rollback,
}

#[derive(Serialize)]
pub struct UpdateInfo {
    version: String,
    body: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "event", content = "data")]
pub enum DownloadEvent {
    Started {
        #[serde(rename = "contentLength")]
        content_length: Option<u64>,
    },
    Progress {
        #[serde(rename = "chunkLength")]
        chunk_length: usize,
    },
    Finished,
}

pub(super) fn updater_config(app: &AppHandle) -> Result<tauri_plugin_updater::Config, String> {
    if super::msix::is_packaged() {
        return Err("The Microsoft Store app is updated by the Store.".to_string());
    }
    let config = app
        .config()
        .plugins
        .0
        .get("updater")
        .cloned()
        .ok_or("The updater is not configured")?;
    serde_json::from_value::<tauri_plugin_updater::Config>(config).map_err(|error| error.to_string())
}

pub(super) fn configured_endpoints(app: &AppHandle) -> Result<Vec<Url>, String> {
    Ok(updater_config(app)?.endpoints)
}

pub(super) fn staged_dir(app: &AppHandle) -> PathBuf {
    crate::home_dir::fuyu_home(app.path())
        .map(|home| home.join("updates").join("staged"))
        .unwrap_or_else(|_| std::env::temp_dir().join("fuyu-updates-staged"))
}

async fn check_group(app: AppHandle, endpoints: Vec<Url>, channel: String) -> Result<Option<Update>, String> {
    let mut builder = app
        .updater_builder()
        .endpoints(endpoints)
        .map_err(|error| error.to_string())?
        .timeout(CHECK_TIMEOUT)
        .configure_client(|client| client.connect_timeout(CONNECT_TIMEOUT).read_timeout(READ_TIMEOUT))
        .version_comparator(move |current, remote| {
            offered_on_channel(&channel, &current.to_string(), &remote.version.to_string())
        });
    if let Some(proxy) = super::updater::proxy_url().map_err(|error| error.to_string())? {
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|error| error.to_string())?
        .check()
        .await
        .map_err(|error| error.to_string())
}

async fn check(app: &AppHandle, channel: &str) -> Result<Option<Update>, String> {
    let configured = manifest_endpoints(&configured_endpoints(app)?);
    let endpoints = channel_endpoints(&configured, channel)?;
    let tasks: Vec<_> = source_groups(endpoints)
        .into_iter()
        .map(|group| tauri::async_runtime::spawn(check_group(app.clone(), group, channel.to_owned())))
        .collect();
    let mut results = Vec::with_capacity(tasks.len());
    for task in tasks {
        results.push(task.await.map_err(|error| error.to_string()).and_then(|result| result));
    }
    pick_newest(results, |update| update.version.as_str())
}

pub(super) async fn check_channel(app: &AppHandle, channel: &str) -> Result<Option<UpdateInfo>, UserError> {
    if channel != "stable" && channel != "beta" {
        return Err(format!("Unknown update channel: {channel}").into());
    }
    change(app, |runtime| runtime.begin_check(channel))?;
    let task_app = app.clone();
    let channel = channel.to_owned();
    let result = tauri::async_runtime::spawn(async move {
        match check(&task_app, &channel).await {
            Ok(found) => {
                let info = found.as_ref().map(|update| UpdateInfo {
                    version: update.version.clone(),
                    body: update.body.clone(),
                });
                change(&task_app, |runtime| {
                    runtime.complete_check(found.map(|update| {
                        let version = update.version.clone();
                        let notes = update.body.clone().unwrap_or_default();
                        (update, version, notes)
                    }));
                    Ok(())
                })?;
                Ok(info)
            }
            Err(error) => {
                change(&task_app, |runtime| {
                    runtime.fail(&error, true);
                    Ok(())
                })?;
                Err(UserError::from(error))
            }
        }
    })
    .await;
    match result {
        Ok(result) => result,
        Err(error) => {
            let detail = error.to_string();
            change(app, |runtime| {
                runtime.fail(&detail, true);
                Ok(())
            })?;
            Err(detail.into())
        }
    }
}

#[tauri::command]
pub async fn updater_check(app: AppHandle, channel: String) -> Result<Option<UpdateInfo>, UserError> {
    let found = check_channel(&app, &channel).await?;
    let remembered = tauri::async_runtime::spawn_blocking(move || remember_channel(&app, channel))
        .await
        .map_err(|error| error.to_string())
        .and_then(|result| result);
    if let Err(error) = remembered {
        eprintln!("could not keep the update channel for the background check: {error}");
    }
    Ok(found)
}

fn remember_channel(app: &AppHandle, picked: String) -> Result<(), String> {
    let settings = crate::kernel::settings();
    let current = app.package_info().version.to_string();
    if normalize_update_channel(settings.text(UPDATE_CHANNEL_KEY), &current).as_str() == picked {
        return Ok(());
    }
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    crate::settings_file::write_key_in(&home, None, UPDATE_CHANNEL_KEY, None, Some(picked)).map(|_| ())
}

fn ensure_upgrade(app: &AppHandle, version: &str) -> Result<(), String> {
    let current = app.package_info().version.to_string();
    if is_newer(&current, version) {
        Ok(())
    } else {
        Err(format!(
            "Fuyu {version} is not newer than the installed {current}. Use Roll back in Settings to install an older version."
        ))
    }
}

pub(super) async fn download(
    app: &AppHandle,
    update: &mut Update,
    on_event: Option<&Channel<DownloadEvent>>,
    purpose: Purpose,
) -> Result<StagedPackage, String> {
    let mut config = updater_config(app)?;
    if purpose == Purpose::Upgrade {
        ensure_upgrade(app, &update.version)?;
        config.require_signed_version = true;
    }
    let dir = staged_dir(app);
    let original = update.download_url.clone();
    let mut attempts = Vec::new();
    for source in download_mirrors::sources(original.as_str()) {
        let Ok(url) = Url::parse(&source.url) else { continue };
        update.download_url = url;
        let _ = change(app, |runtime| {
            runtime.snapshot.download_source = Some(source.name.to_string());
            runtime.snapshot.downloaded = 0;
            runtime.snapshot.total = 0;
            Ok(())
        });
        let result = download_from(app, update, &config, &dir, on_event).await;
        update.download_url = original.clone();
        match result {
            Ok(staged) => return Ok(staged),
            Err(error) => {
                let failure = error.to_failure();
                let disk = failure.kind == FailureKind::Storage;
                attempts.push((source.name, failure));
                if disk {
                    break;
                }
            }
        }
    }
    let what = format!("Fuyu {}", update.version);
    Err(Exhausted { attempts }.to_user_error(&what).to_string())
}

async fn download_from(
    app: &AppHandle,
    update: &Update,
    config: &tauri_plugin_updater::Config,
    dir: &std::path::Path,
    on_event: Option<&Channel<DownloadEvent>>,
) -> Result<StagedPackage, StageError> {
    let mut started = false;
    let mut pending: usize = 0;
    let mut reported = Instant::now();
    let headers: Vec<(String, String)> = update
        .headers
        .iter()
        .filter_map(|(name, value)| value.to_str().ok().map(|v| (name.as_str().to_owned(), v.to_owned())))
        .collect();
    let proxy = update.proxy.as_ref().map(Url::as_str);
    let request = DownloadRequest {
        url: update.download_url.as_str(),
        signature: &update.signature,
        pubkey: &config.pubkey,
        announced_version: &update.version,
        require_signed_version: config.require_signed_version,
        max_bytes: MAX_PACKAGE_BYTES,
        headers: &headers,
        timeout: update.timeout,
        proxy,
        no_proxy: update.no_proxy,
        dangerous_accept_invalid_certs: config.dangerous_accept_invalid_certs,
        dangerous_accept_invalid_hostnames: config.dangerous_accept_invalid_hostnames,
        staged_dir: dir,
    };
    let result = download_to_disk(
        request,
        |chunk_length, content_length| {
            pending = pending.saturating_add(chunk_length);
            if !started || reported.elapsed() >= PROGRESS_EVERY {
                let bytes = std::mem::take(&mut pending);
                reported = Instant::now();
                let _ = change(app, |runtime| {
                    if !started {
                        runtime.snapshot.total = content_length.unwrap_or(0);
                    }
                    runtime.snapshot.downloaded = runtime.snapshot.downloaded.saturating_add(bytes);
                    Ok(())
                });
            }
            if !started {
                started = true;
                if let Some(channel) = on_event {
                    let _ = channel.send(DownloadEvent::Started { content_length });
                }
            }
            if let Some(channel) = on_event {
                let _ = channel.send(DownloadEvent::Progress { chunk_length });
            }
        },
        || {
            let _ = change(app, |runtime| {
                if runtime.snapshot.total > 0 {
                    runtime.snapshot.downloaded = usize::try_from(runtime.snapshot.total).unwrap_or(usize::MAX);
                }
                Ok(())
            });
            if let Some(channel) = on_event {
                let _ = channel.send(DownloadEvent::Finished);
            }
        },
    )
    .await?;
    Ok(result.package)
}

pub(super) fn join_error(app: &AppHandle, error: impl std::fmt::Display) -> UserError {
    let detail = error.to_string();
    let _ = change(app, |runtime| {
        runtime.fail(&detail, false);
        Ok(())
    });
    UserError::from(detail)
}

pub(super) async fn download_version(
    app: &AppHandle,
    expected_version: &str,
    expected_channel: &str,
) -> Result<(), UserError> {
    super::updater::refuse_portable()?;
    let mut update = change(app, |runtime| runtime.begin_download(expected_version, expected_channel))?;
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let task_app = app.clone();
    let result = tauri::async_runtime::spawn(async move {
        let mut update = update;
        match download(&task_app, &mut update, None, Purpose::Upgrade).await {
            Ok(staged) => change(&task_app, |runtime| {
                runtime.finish_download(update, staged);
                Ok(())
            }),
            Err(error) => {
                change(&task_app, |runtime| {
                    runtime.download_failed(update, &error);
                    Ok(())
                })?;
                Err(UserError::from(error))
            }
        }
    })
    .await;
    result.unwrap_or_else(|error| Err(join_error(app, error)))
}

#[tauri::command]
pub async fn updater_download(
    app: AppHandle,
    expected_version: String,
    expected_channel: String,
) -> Result<(), UserError> {
    download_version(&app, &expected_version, &expected_channel).await
}

async fn install_internal(
    app: &AppHandle,
    on_event: Option<Channel<DownloadEvent>>,
    expected_version: Option<&str>,
    expected_channel: Option<&str>,
) -> Result<(), UserError> {
    super::updater::refuse_portable()?;
    let (mut update, ready) = change(app, |runtime| {
        runtime.begin_install(expected_version, expected_channel)
    })?;
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let task_app = app.clone();
    let result = tauri::async_runtime::spawn(async move {
        let result = async {
            ensure_upgrade(&task_app, &update.version)?;
            let staged = match ready {
                Some(staged) => {
                    if let Some(channel) = on_event.as_ref() {
                        let _ = channel.send(DownloadEvent::Finished);
                    }
                    staged
                }
                None => download(&task_app, &mut update, on_event.as_ref(), Purpose::Upgrade).await?,
            };
            let _ = change(&task_app, |runtime| {
                runtime.snapshot.stage = Stage::Installing;
                Ok(())
            });
            let bytes = staged.read_verified()?;
            let installed = update.install(bytes).map_err(|error| error.to_string());
            drop(staged);
            installed
        }
        .await;
        change(&task_app, |runtime| {
            match &result {
                Ok(()) => runtime.snapshot.stage = Stage::Done,
                Err(error) => runtime.fail(error, false),
            }
            Ok(())
        })?;
        if result.is_ok() {
            restart_after_install(&task_app);
        }
        result.map_err(UserError::from)
    })
    .await;
    result.unwrap_or_else(|error| Err(join_error(app, error)))
}

pub(super) async fn install_ready(
    app: &AppHandle,
    expected_version: &str,
    expected_channel: &str,
) -> Result<(), UserError> {
    install_internal(app, None, Some(expected_version), Some(expected_channel)).await
}

#[tauri::command]
pub async fn updater_install(
    app: AppHandle,
    on_event: Channel<DownloadEvent>,
    expected_version: Option<String>,
    expected_channel: Option<String>,
) -> Result<(), UserError> {
    install_internal(&app, Some(on_event), expected_version.as_deref(), expected_channel.as_deref()).await
}

pub(super) fn restart_after_install(app: &AppHandle) {
    const SETTLE: Duration = Duration::from_millis(1500);
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("update-restart".into()).spawn(move || {
        std::thread::sleep(SETTLE);
        app.request_restart();
    });
    if let Err(error) = spawned {
        eprintln!("[updater] could not schedule the restart: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::channel_endpoints;

    #[test]
    fn the_shipped_endpoints_have_a_beta_channel() {
        let config: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json"))
            .expect("tauri.conf.json must be valid JSON");
        let updater: tauri_plugin_updater::Config =
            serde_json::from_value(config["plugins"]["updater"].clone())
                .expect("plugins.updater must deserialize");
        let beta = channel_endpoints(&updater.endpoints, "beta").expect("beta endpoints");
        assert_eq!(beta.len(), 2 * updater.endpoints.len());
        assert_eq!(beta[0].as_str(), "https://fuyu.tix.xin/api/update/beta/latest.json");
        assert_eq!(updater.endpoints[0].as_str(), "https://fuyu.tix.xin/api/update/stable/latest.json");
    }
}
