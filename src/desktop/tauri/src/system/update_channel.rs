use std::time::{Duration, Instant};

use super::download_mirrors::{self, Exhausted, Failure, FailureKind, CONNECT_TIMEOUT, READ_TIMEOUT};
use super::update_runtime::{change, Stage};
use crate::user_error::UserError;

use serde::Serialize;
use tauri::{ipc::Channel, AppHandle, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

pub(super) const STABLE_MANIFEST: &str = "releases/latest/download/latest.json";
const BETA_MANIFEST: &str = "releases/download/beta-channel/latest.json";
const SITE_STABLE_MANIFEST: &str = "/api/update/stable/latest.json";
const SITE_BETA_MANIFEST: &str = "/api/update/beta/latest.json";
pub(super) const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
pub(super) const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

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

pub(crate) fn channel_endpoints(configured: &[Url], channel: &str) -> Result<Vec<Url>, String> {
    match channel {
        "stable" => Ok(configured.to_vec()),
        "beta" => {
            let mut endpoints = configured
                .iter()
                .map(|endpoint| {
                    let url = endpoint.as_str();
                    let beta = [(STABLE_MANIFEST, BETA_MANIFEST), (SITE_STABLE_MANIFEST, SITE_BETA_MANIFEST)]
                        .iter()
                        .find_map(|(stable, beta)| url.strip_suffix(stable).map(|base| format!("{base}{beta}")))
                        .ok_or_else(|| format!("Cannot derive the beta channel from {url}"))?;
                    Url::parse(&beta).map_err(|error| error.to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            endpoints.extend_from_slice(configured);
            Ok(endpoints)
        }
        other => Err(format!("Unknown update channel: {other}")),
    }
}

pub(super) fn configured_endpoints(app: &AppHandle) -> Result<Vec<Url>, String> {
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
    serde_json::from_value::<tauri_plugin_updater::Config>(config)
        .map(|config| config.endpoints)
        .map_err(|error| error.to_string())
}

pub(crate) fn source_groups(endpoints: Vec<Url>) -> Vec<Vec<Url>> {
    let (site, github): (Vec<Url>, Vec<Url>) = endpoints.into_iter().partition(|endpoint| {
        let path = endpoint.path();
        path.ends_with(SITE_STABLE_MANIFEST) || path.ends_with(SITE_BETA_MANIFEST)
    });
    [site, github].into_iter().filter(|group| !group.is_empty()).collect()
}

pub(crate) fn pick_newest<T>(results: Vec<Result<Option<T>, String>>, version: impl Fn(&T) -> &str) -> Result<Option<T>, String> {
    let parsed = |found: &T| semver::Version::parse(version(found)).ok();
    let mut newest: Option<T> = None;
    let mut answered = false;
    let mut errors = Vec::new();
    for result in results {
        match result {
            Ok(found) => {
                answered = true;
                if let Some(found) = found {
                    let better = match &newest {
                        None => true,
                        Some(current) => parsed(&found) > parsed(current),
                    };
                    if better {
                        newest = Some(found);
                    }
                }
            }
            Err(error) => errors.push(error),
        }
    }
    if answered {
        Ok(newest)
    } else {
        Err(errors.join("; "))
    }
}

async fn check_group(app: AppHandle, endpoints: Vec<Url>) -> Result<Option<Update>, String> {
    let mut builder = app
        .updater_builder()
        .endpoints(endpoints)
        .map_err(|error| error.to_string())?
        .timeout(CHECK_TIMEOUT)
        .configure_client(|client| client.connect_timeout(CONNECT_TIMEOUT).read_timeout(READ_TIMEOUT));
    if let Some(proxy) = super::updater::proxy_url().map_err(|error| error.to_string())? {
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|error| error.to_string())?
        .check().await.map_err(|error| error.to_string())
}

async fn check(app: &AppHandle, channel: &str) -> Result<Option<Update>, String> {
    let configured = download_mirrors::apply_to_endpoints(&configured_endpoints(app)?, &download_mirrors::current_settings());
    let endpoints = channel_endpoints(&configured, channel)?;
    let tasks: Vec<_> = source_groups(endpoints)
        .into_iter()
        .map(|group| tauri::async_runtime::spawn(check_group(app.clone(), group)))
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
                change(&task_app, |runtime| { runtime.fail(&error, true); Ok(()) })?;
                Err(UserError::from(error))
            }
        }
    }).await;
    match result {
        Ok(result) => result,
        Err(error) => {
            let detail = error.to_string();
            change(app, |runtime| { runtime.fail(&detail, true); Ok(()) })?;
            Err(detail.into())
        }
    }
}

#[tauri::command]
pub async fn updater_check(app: AppHandle, channel: String) -> Result<Option<UpdateInfo>, UserError> {
    check_channel(&app, &channel).await
}

fn classify(error: &tauri_plugin_updater::Error) -> Failure {
    use tauri_plugin_updater::Error;
    match error {
        Error::Reqwest(error) => Failure::from_reqwest(error),
        Error::Network(message) => Failure::new(FailureKind::Status, message.clone()),
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) => Failure::new(FailureKind::Invalid, error.to_string()),
        other => Failure::new(FailureKind::Unreachable, other.to_string()),
    }
}

pub(super) async fn download(app: &AppHandle, update: &mut Update, on_event: Option<&Channel<DownloadEvent>>) -> Result<Vec<u8>, String> {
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
        let result = download_from(app, update, on_event).await;
        update.download_url = original.clone();
        match result {
            Ok(bytes) => return Ok(bytes),
            Err(error) => attempts.push((source.name, classify(&error))),
        }
    }
    let what = format!("Fuyu {}", update.version);
    Err(Exhausted { attempts }.to_user_error(&what).to_string())
}

async fn download_from(app: &AppHandle, update: &Update, on_event: Option<&Channel<DownloadEvent>>) -> Result<Vec<u8>, tauri_plugin_updater::Error> {
    let mut started = false;
    let mut pending: usize = 0;
    let mut reported = Instant::now();
    update.download(
        |chunk_length, content_length| {
            pending = pending.saturating_add(chunk_length);
            if !started || reported.elapsed() >= PROGRESS_EVERY {
                let bytes = std::mem::take(&mut pending);
                reported = Instant::now();
                let _ = change(app, |runtime| {
                    if !started { runtime.snapshot.total = content_length.unwrap_or(0); }
                    runtime.snapshot.downloaded = runtime.snapshot.downloaded.saturating_add(bytes);
                    Ok(())
                });
            }
            if !started {
                started = true;
                if let Some(channel) = on_event { let _ = channel.send(DownloadEvent::Started { content_length }); }
            }
            if let Some(channel) = on_event { let _ = channel.send(DownloadEvent::Progress { chunk_length }); }
        },
        || {
            let _ = change(app, |runtime| {
                if runtime.snapshot.total > 0 {
                    runtime.snapshot.downloaded = usize::try_from(runtime.snapshot.total).unwrap_or(usize::MAX);
                }
                Ok(())
            });
            if let Some(channel) = on_event { let _ = channel.send(DownloadEvent::Finished); }
        },
    ).await
}

pub(super) fn join_error(app: &AppHandle, error: impl std::fmt::Display) -> UserError {
    let detail = error.to_string();
    let _ = change(app, |runtime| { runtime.fail(&detail, false); Ok(()) });
    UserError::from(detail)
}

pub(super) async fn download_version(app: &AppHandle, expected_version: &str, expected_channel: &str) -> Result<(), UserError> {
    super::updater::refuse_portable()?;
    let mut update = change(app, |runtime| runtime.begin_download(expected_version, expected_channel))?;
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let task_app = app.clone();
    let result = tauri::async_runtime::spawn(async move {
        let mut update = update;
        match download(&task_app, &mut update, None).await {
            Ok(bytes) => change(&task_app, |runtime| { runtime.finish_download(update, bytes); Ok(()) }),
            Err(error) => {
                change(&task_app, |runtime| { runtime.download_failed(update, &error); Ok(()) })?;
                Err(UserError::from(error))
            }
        }
    }).await;
    result.unwrap_or_else(|error| Err(join_error(app, error)))
}

#[tauri::command]
pub async fn updater_download(app: AppHandle, expected_version: String, expected_channel: String) -> Result<(), UserError> {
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
            let bytes = match ready {
                Some(bytes) => {
                    if let Some(channel) = on_event.as_ref() {
                        let _ = channel.send(DownloadEvent::Finished);
                    }
                    bytes
                }
                None => download(&task_app, &mut update, on_event.as_ref()).await?,
            };
            let _ = change(&task_app, |runtime| { runtime.snapshot.stage = Stage::Installing; Ok(()) });
            update.install(bytes).map_err(|error| error.to_string())
        }.await;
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
    }).await;
    result.unwrap_or_else(|error| Err(join_error(app, error)))
}

pub(super) async fn install_ready(app: &AppHandle, expected_version: &str, expected_channel: &str) -> Result<(), UserError> {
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
    use super::*;

    fn urls(list: &[&str]) -> Vec<Url> {
        list.iter().filter_map(|url| Url::parse(url).ok()).collect()
    }

    #[test]
    fn stable_keeps_the_configured_endpoints() {
        let configured = urls(&["https://github.com/o/r/releases/latest/download/latest.json"]);
        assert_eq!(channel_endpoints(&configured, "stable"), Ok(configured));
    }

    #[test]
    fn beta_reads_the_beta_manifest_on_every_mirror_then_falls_back_to_stable() {
        let configured = urls(&[
            "https://github.com/o/r/releases/latest/download/latest.json",
            "https://ghfast.top/https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        let beta = urls(&[
            "https://github.com/o/r/releases/download/beta-channel/latest.json",
            "https://ghfast.top/https://github.com/o/r/releases/download/beta-channel/latest.json",
            "https://github.com/o/r/releases/latest/download/latest.json",
            "https://ghfast.top/https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        assert_eq!(channel_endpoints(&configured, "beta"), Ok(beta));
    }

    #[test]
    fn beta_derives_the_site_beta_manifest_before_the_github_ones() {
        let configured = urls(&[
            "https://fuyu.tix.xin/api/update/stable/latest.json",
            "https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        let beta = urls(&[
            "https://fuyu.tix.xin/api/update/beta/latest.json",
            "https://github.com/o/r/releases/download/beta-channel/latest.json",
            "https://fuyu.tix.xin/api/update/stable/latest.json",
            "https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        assert_eq!(channel_endpoints(&configured, "beta"), Ok(beta));
    }

    #[test]
    fn unknown_channels_and_unrecognized_endpoints_are_refused() {
        let configured = urls(&["https://example.com/update.json"]);
        assert!(channel_endpoints(&configured, "beta").is_err());
        assert!(channel_endpoints(&configured, "nightly").is_err());
    }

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

    #[test]
    fn the_site_and_github_are_checked_as_separate_sources() {
        let endpoints = urls(&[
            "https://fuyu.tix.xin/api/update/beta/latest.json",
            "https://github.com/o/r/releases/download/beta-channel/latest.json",
            "https://fuyu.tix.xin/api/update/stable/latest.json",
            "https://ghfast.top/https://github.com/o/r/releases/latest/download/latest.json",
        ]);
        let groups = source_groups(endpoints.clone());
        assert_eq!(groups, vec![
            vec![endpoints[0].clone(), endpoints[2].clone()],
            vec![endpoints[1].clone(), endpoints[3].clone()],
        ]);
        assert_eq!(source_groups(urls(&["https://github.com/o/r/releases/latest/download/latest.json"])).len(), 1);
    }

    fn pick(results: Vec<Result<Option<&'static str>, String>>) -> Result<Option<&'static str>, String> {
        pick_newest(results, |version| version)
    }

    #[test]
    fn a_stale_site_does_not_hide_a_newer_github_release() {
        assert_eq!(pick(vec![Ok(Some("0.3.12-beta.1")), Ok(Some("0.3.12-beta.3"))]), Ok(Some("0.3.12-beta.3")));
        assert_eq!(pick(vec![Ok(Some("0.3.12")), Ok(Some("0.3.12-beta.3"))]), Ok(Some("0.3.12")));
        assert_eq!(pick(vec![Ok(None), Ok(Some("0.3.12-beta.3"))]), Ok(Some("0.3.12-beta.3")));
    }

    #[test]
    fn one_unreachable_source_is_not_an_error_but_both_are() {
        assert_eq!(pick(vec![Err("site down".into()), Ok(Some("0.3.12"))]), Ok(Some("0.3.12")));
        assert_eq!(pick(vec![Ok(None), Err("github down".into())]), Ok(None));
        assert_eq!(pick(vec![Err("a".into()), Err("b".into())]), Err("a; b".to_string()));
    }
}
