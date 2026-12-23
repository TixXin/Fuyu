use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use super::download_mirrors::{self, race, Exhausted, Failure, FailureKind, CONNECT_TIMEOUT, READ_TIMEOUT};
use super::update_runtime::{change, Stage};
use crate::user_error::UserError;
use fuyu_kernel::system::{
    download_mirrors::Source,
    update::{
        channel::{channel_endpoints, newest_answer, source_groups, Answer},
        policy::{is_newer, manifest_endpoints, offered_on_channel},
        prefs::{normalize_update_channel, UPDATE_CHANNEL_KEY},
        staged::{download_to_disk, DownloadRequest, KeptPart, StageError, StagedPackage, MAX_PACKAGE_BYTES},
    },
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

async fn check(app: &AppHandle, channel: &str) -> Result<Answer<Update>, String> {
    let configured = manifest_endpoints(&configured_endpoints(app)?);
    let endpoints = channel_endpoints(&configured, channel)?;
    let checks = source_groups(endpoints)
        .into_iter()
        .map(|(origin, group)| (origin, check_group(app.clone(), group, channel.to_owned())))
        .collect();
    newest_answer(checks, |update| update.version.as_str()).await
}

fn is_channel(name: &str) -> bool {
    name == "stable" || name == "beta"
}

pub(super) async fn check_channel(app: &AppHandle, channel: &str) -> Result<Option<UpdateInfo>, UserError> {
    if !is_channel(channel) {
        return Err(format!("Unknown update channel: {channel}").into());
    }
    change(app, |runtime| runtime.begin_check(channel))?;
    let task_app = app.clone();
    let channel = channel.to_owned();
    let result = tauri::async_runtime::spawn(async move {
        match check(&task_app, &channel).await {
            Ok(Answer { found, complete }) => change(&task_app, |runtime| {
                let found = found.map(|update| {
                    let version = update.version.clone();
                    let notes = update.body.clone().unwrap_or_default();
                    (update, version, notes)
                });
                runtime.complete_check(found, complete);
                Ok(runtime.offered().map(|(version, notes)| UpdateInfo {
                    version: version.to_owned(),
                    body: (!notes.is_empty()).then(|| notes.to_owned()),
                }))
            }),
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

#[tauri::command]
pub async fn updater_keep_channel(app: AppHandle, channel: Option<String>) -> Result<Option<String>, UserError> {
    if let Some(unknown) = channel.as_deref().filter(|name| !is_channel(name)) {
        return Err(format!("Unknown update channel: {unknown}").into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
        keep_channel_in(&home, channel)
    })
    .await
    .map_err(|error| UserError::from(error.to_string()))?
    .map_err(UserError::from)
}

pub(super) fn keep_channel_in(home: &Path, channel: Option<String>) -> Result<Option<String>, String> {
    let kept = crate::settings_file::read_key_in(home, UPDATE_CHANNEL_KEY)?;
    if kept != channel {
        crate::settings_file::write_key_in(home, None, UPDATE_CHANNEL_KEY, kept.clone(), channel)?;
    }
    Ok(kept.filter(|name| is_channel(name)))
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

struct PackageDownload<'a> {
    version: &'a str,
    signature: &'a str,
    pubkey: &'a str,
    require_signed_version: bool,
    headers: &'a [(String, String)],
    timeout: Option<Duration>,
    proxy: Option<&'a str>,
    no_proxy: bool,
    dangerous_accept_invalid_certs: bool,
    dangerous_accept_invalid_hostnames: bool,
    staged_dir: &'a std::path::Path,
}

async fn download_from_sources(
    sources: &[Source],
    package: &PackageDownload<'_>,
    hedge: bool,
    mut on_source: impl FnMut(&'static str),
    on_chunk: impl FnMut(bool, usize, Option<u64>),
    on_finish: impl FnMut(),
) -> Result<StagedPackage, UserError> {
    let sources: Vec<Source> = sources.iter().filter(|source| Url::parse(&source.url).is_ok()).cloned().collect();
    if let Some(first) = sources.first() {
        on_source(first.name);
    }
    let report = Mutex::new((on_source, on_chunk, on_finish));
    let lock = || report.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = KeptPart::default();
    let kept = &kept;
    let disk_failed = |failure: &Failure| failure.kind == FailureKind::Storage;
    race(sources, hedge, disk_failed, |source, lane| async move {
        loop {
            let request = DownloadRequest {
                url: &source.url,
                signature: package.signature,
                pubkey: package.pubkey,
                announced_version: package.version,
                require_signed_version: package.require_signed_version,
                max_bytes: MAX_PACKAGE_BYTES,
                headers: package.headers,
                timeout: package.timeout,
                proxy: package.proxy,
                no_proxy: package.no_proxy,
                dangerous_accept_invalid_certs: package.dangerous_accept_invalid_certs,
                dangerous_accept_invalid_hostnames: package.dangerous_accept_invalid_hostnames,
                staged_dir: package.staged_dir,
            };
            let mut first_chunk = true;
            let on_chunk = |chunk_length, content_length| {
                let mut report = lock();
                let is_first = std::mem::replace(&mut first_chunk, false);
                if is_first {
                    (report.0)(source.name);
                }
                (report.1)(is_first, chunk_length, content_length);
            };
            match download_to_disk(request, &lane, kept, on_chunk, || (lock().2)()).await {
                Err(StageError::Stale) => {}
                done => return done.map(|staged| staged.package).map_err(|error| error.to_failure()),
            }
        }
    })
    .await
    .map(|(package, _)| package)
    .map_err(|attempts| Exhausted { attempts }.to_user_error(&format!("Fuyu {}", package.version)))
}

pub(super) async fn download(
    app: &AppHandle,
    update: &mut Update,
    on_event: Option<&Channel<DownloadEvent>>,
    purpose: Purpose,
) -> Result<StagedPackage, UserError> {
    let mut config = updater_config(app)?;
    if purpose == Purpose::Upgrade {
        ensure_upgrade(app, &update.version)?;
        config.require_signed_version = true;
    }
    let dir = staged_dir(app);
    let sources = download_mirrors::sources(update.download_url.as_str());
    let headers: Vec<(String, String)> = update
        .headers
        .iter()
        .filter_map(|(name, value)| value.to_str().ok().map(|v| (name.as_str().to_owned(), v.to_owned())))
        .collect();
    let proxy = update.proxy.as_ref().map(Url::as_str);
    let package = PackageDownload {
        version: &update.version,
        signature: &update.signature,
        pubkey: &config.pubkey,
        require_signed_version: config.require_signed_version,
        headers: &headers,
        timeout: update.timeout,
        proxy,
        no_proxy: update.no_proxy,
        dangerous_accept_invalid_certs: config.dangerous_accept_invalid_certs,
        dangerous_accept_invalid_hostnames: config.dangerous_accept_invalid_hostnames,
        staged_dir: &dir,
    };
    let mut pending: usize = 0;
    let mut reported = Instant::now();
    download_from_sources(
        &sources,
        &package,
        download_mirrors::hedging(),
        |source_name| {
            let _ = change(app, |runtime| {
                runtime.snapshot.download_source = Some(source_name.to_string());
                runtime.snapshot.downloaded = 0;
                runtime.snapshot.total = 0;
                Ok(())
            });
        },
        |is_first, chunk_length, content_length| {
            if is_first {
                pending = 0;
                reported = Instant::now();
            }
            pending = pending.saturating_add(chunk_length);
            if is_first || reported.elapsed() >= PROGRESS_EVERY {
                let bytes = std::mem::take(&mut pending);
                reported = Instant::now();
                let _ = change(app, |runtime| {
                    if is_first {
                        runtime.snapshot.total = content_length.unwrap_or(0);
                    }
                    runtime.snapshot.downloaded = runtime.snapshot.downloaded.saturating_add(bytes);
                    Ok(())
                });
            }
            if is_first {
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
    .await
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
                    runtime.download_failed(update, &error.to_string());
                    Ok(())
                })?;
                Err(error)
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
            crate::recording::stop_before_update(&task_app);
            let installed = update.install(bytes).map_err(|error| UserError::from(error.to_string()));
            drop(staged);
            installed
        }
        .await;
        change(&task_app, |runtime| {
            match &result {
                Ok(()) => runtime.snapshot.stage = Stage::Done,
                Err(error) => runtime.fail(&error.to_string(), false),
            }
            Ok(())
        })?;
        if result.is_ok() {
            restart_after_install(&task_app);
        }
        result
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
#[path = "update_channel_keep_tests.rs"]
mod keep_tests;

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
        thread,
        time::Duration,
    };

    use base64::Engine;
    use fuyu_kernel::system::download_mirrors::Source;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::json;

    use super::{channel_endpoints, download_from_sources, PackageDownload};

    fn sign_legacy_payload(payload: &[u8], trusted_comment: &str) -> (String, String) {
        let keypair = Ed25519KeyPair::from_seed_unchecked(&[0x42u8; 32]).unwrap();
        let key_id = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        let mut pub_bin = Vec::with_capacity(42);
        pub_bin.extend_from_slice(b"Ed");
        pub_bin.extend_from_slice(&key_id);
        pub_bin.extend_from_slice(keypair.public_key().as_ref());
        let pub_text = format!(
            "untrusted comment: test minisign public key\n{}",
            base64::engine::general_purpose::STANDARD.encode(&pub_bin)
        );
        let sig_raw = keypair.sign(payload);
        let mut sig_bin = Vec::with_capacity(74);
        sig_bin.extend_from_slice(b"Ed");
        sig_bin.extend_from_slice(&key_id);
        sig_bin.extend_from_slice(sig_raw.as_ref());
        let mut global_input = Vec::with_capacity(64 + trusted_comment.len());
        global_input.extend_from_slice(sig_raw.as_ref());
        global_input.extend_from_slice(trusted_comment.as_bytes());
        let global_sig = keypair.sign(&global_input);
        let sig_text = format!(
            "untrusted comment: test signature\n{}\ntrusted comment: {trusted_comment}\n{}",
            base64::engine::general_purpose::STANDARD.encode(&sig_bin),
            base64::engine::general_purpose::STANDARD.encode(global_sig.as_ref()),
        );
        (
            base64::engine::general_purpose::STANDARD.encode(pub_text.as_bytes()),
            base64::engine::general_purpose::STANDARD.encode(sig_text.as_bytes()),
        )
    }

    #[test]
    fn unwritable_staged_dir_stops_at_first_source_and_keeps_storage_error_code_and_args() {
        let payload = b"signed update package".to_vec();
        let (pubkey, signature) = sign_legacy_payload(&payload, "timestamp:1700000000\tversion:1.2.3");

        let first = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let first_url = format!("http://{}/update.tar.gz", first.server_addr());
        let first_handle = thread::spawn(move || {
            if let Ok(Some(request)) = first.recv_timeout(Duration::from_secs(10)) {
                let _ = request.respond(tiny_http::Response::from_data(payload));
            }
        });

        let second = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let second_url = format!("http://{}/update.tar.gz", second.server_addr());
        let second_hits = Arc::new(AtomicUsize::new(0));
        let second_hits_clone = Arc::clone(&second_hits);
        let second_handle = thread::spawn(move || {
            if let Ok(Some(request)) = second.recv_timeout(Duration::from_millis(300)) {
                second_hits_clone.fetch_add(1, Ordering::SeqCst);
                let _ = request.respond(tiny_http::Response::from_data(Vec::new()));
            }
        });

        let dir = std::env::temp_dir().join(format!("fuyu-update-channel-storage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let blocked = dir.join("taken");
        fs::write(&blocked, b"file blocking directory creation").unwrap();

        let sources = vec![
            Source { name: "GitHub", url: first_url },
            Source { name: "gh-proxy.org", url: second_url },
        ];
        let package = PackageDownload {
            version: "1.2.3",
            signature: &signature,
            pubkey: &pubkey,
            require_signed_version: true,
            headers: &[],
            timeout: Some(Duration::from_secs(10)),
            proxy: None,
            no_proxy: true,
            dangerous_accept_invalid_certs: false,
            dangerous_accept_invalid_hostnames: false,
            staged_dir: &blocked,
        };

        let mut tried_sources = Vec::new();
        let error = tauri::async_runtime::block_on(download_from_sources(
            &sources,
            &package,
            true,
            |name| tried_sources.push(name),
            |_, _, _| {},
            || {},
        ))
        .unwrap_err();

        first_handle.join().unwrap();
        second_handle.join().unwrap();
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(tried_sources, vec!["GitHub"]);
        assert_eq!(second_hits.load(Ordering::SeqCst), 0);
        let serialized = serde_json::to_value(&error).unwrap();
        assert_eq!(serialized["code"], json!("download.storage"));
        assert_eq!(serialized["args"], json!({ "what": "Fuyu 1.2.3", "tried": "GitHub" }));
        assert!(serialized["detail"].as_str().unwrap().contains("GitHub:"));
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
}
