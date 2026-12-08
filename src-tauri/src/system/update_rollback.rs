use semver::Version;
use tauri::{AppHandle, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

use super::download_mirrors::{self, CONNECT_TIMEOUT, READ_TIMEOUT};
use super::update_channel::{
    configured_endpoints, download, join_error, restart_after_install, CHECK_TIMEOUT, DOWNLOAD_TIMEOUT,
    STABLE_MANIFEST,
};
use super::update_runtime::{change, Stage};
use crate::user_error::UserError;

pub(crate) const MIN_ROLLBACK_VERSION: &str = "0.3.11";

fn invalid_target(version: &str) -> UserError {
    UserError::new(
        "updater.rollbackInvalid",
        "This version cannot be rolled back to from the current island.",
    )
    .arg("version", version)
}

fn unavailable_target(version: &str) -> UserError {
    UserError::new(
        "updater.rollbackUnavailable",
        "No signed installer for this platform was found for the selected version.",
    )
    .arg("version", version)
}

pub(crate) fn validate_rollback_target(current: &str, target: &str) -> Result<Version, UserError> {
    let trimmed = target.trim().strip_prefix('v').unwrap_or(target.trim());
    let parsed_target = Version::parse(trimmed).map_err(|_| invalid_target(target))?;
    if !parsed_target.build.is_empty() {
        return Err(invalid_target(target));
    }
    let parsed_current = Version::parse(current.trim().strip_prefix('v').unwrap_or(current.trim()))
        .map_err(|_| invalid_target(target))?;
    let Ok(min_version) = Version::parse(MIN_ROLLBACK_VERSION) else {
        return Err(invalid_target(target));
    };
    if parsed_target >= parsed_current || parsed_target < min_version {
        return Err(invalid_target(&parsed_target.to_string()));
    }
    Ok(parsed_target)
}

pub(crate) fn rollback_endpoints(
    configured: &[Url],
    target: &Version,
    settings: &download_mirrors::GithubMirrorSettings,
) -> Result<Vec<Url>, String> {
    let manifest_path = format!("releases/download/v{target}/latest.json");
    let base = configured
        .iter()
        .find_map(|endpoint| {
            let raw = download_mirrors::strip_mirror_prefix(endpoint.as_str());
            if !download_mirrors::is_github(raw) {
                return None;
            }
            raw.strip_suffix(STABLE_MANIFEST).map(str::to_owned)
        })
        .ok_or_else(|| "Cannot derive a GitHub release endpoint for rollback".to_string())?;
    let raw_url = Url::parse(&format!("{base}{manifest_path}")).map_err(|error| error.to_string())?;
    Ok(download_mirrors::apply_to_endpoints(&[raw_url], settings))
}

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
        match download(&task_app, &mut update, None).await {
            Ok(bytes) => change(&task_app, |runtime| {
                runtime.finish_rollback_prepare(update, bytes);
                Ok(())
            }),
            Err(error) => {
                let _ = change(&task_app, |runtime| {
                    runtime.fail(&error, false);
                    Ok(())
                });
                Err(UserError::from(error))
            }
        }
    })
    .await;
    result.unwrap_or_else(|error| Err(join_error(&app, error)))
}

#[tauri::command]
pub async fn updater_rollback_install(app: AppHandle, expected_version: String) -> Result<(), UserError> {
    super::updater::refuse_portable()?;
    let (update, bytes) = change(&app, |runtime| runtime.begin_rollback_install(&expected_version))?;
    let task_app = app.clone();
    let result = tauri::async_runtime::spawn(async move {
        let install_result = update.install(bytes).map_err(|error| error.to_string());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::update_runtime::{OperationKind, Runtime};

    fn urls(list: &[&str]) -> Vec<Url> {
        list.iter().filter_map(|url| Url::parse(url).ok()).collect()
    }

    #[test]
    fn rollback_target_must_be_older_and_not_below_floor() {
        assert_eq!(
            validate_rollback_target("0.3.16-beta.12", "0.3.16-beta.11").unwrap().to_string(),
            "0.3.16-beta.11"
        );
        assert_eq!(
            validate_rollback_target("0.3.16-beta.12", "v0.3.15").unwrap().to_string(),
            "0.3.15"
        );
        assert_eq!(
            validate_rollback_target("0.3.16", MIN_ROLLBACK_VERSION).unwrap().to_string(),
            MIN_ROLLBACK_VERSION
        );
        assert_eq!(validate_rollback_target("0.3.16", "0.3.16").unwrap_err().code(), "updater.rollbackInvalid");
        assert_eq!(validate_rollback_target("0.3.15", "0.3.16").unwrap_err().code(), "updater.rollbackInvalid");
        assert_eq!(validate_rollback_target("0.3.16", "0.3.10").unwrap_err().code(), "updater.rollbackInvalid");
        assert_eq!(validate_rollback_target("0.3.16", "0.3.15+meta").unwrap_err().code(), "updater.rollbackInvalid");
        assert_eq!(validate_rollback_target("0.3.16", "../evil").unwrap_err().code(), "updater.rollbackInvalid");
    }

    #[test]
    fn rollback_endpoints_derive_version_tag_manifest_from_github_source() {
        let configured = urls(&[
            "https://fuyu.tix.xin/api/update/stable/latest.json",
            "https://github.com/TixXin/fuyu/releases/latest/download/latest.json",
            "https://ghfast.top/https://github.com/TixXin/fuyu/releases/latest/download/latest.json",
        ]);
        let target = Version::parse("0.3.15").unwrap();
        let endpoints = rollback_endpoints(&configured, &target, &download_mirrors::GithubMirrorSettings::default()).unwrap();
        assert!(endpoints
            .iter()
            .any(|url| url.as_str() == "https://github.com/TixXin/fuyu/releases/download/v0.3.15/latest.json"));
        assert!(endpoints.iter().all(|url| url.as_str().ends_with("/releases/download/v0.3.15/latest.json")));
    }

    #[test]
    fn rollback_runtime_isolates_prepared_package_from_upgrade_flow() {
        let mut runtime: Runtime<u8> = Runtime::new();
        runtime.begin_rollback_prepare("0.3.15").unwrap();
        assert_eq!(runtime.snapshot.operation, OperationKind::Rollback);
        assert_eq!(runtime.snapshot.stage, Stage::Downloading);
        assert_eq!(runtime.snapshot.next_version, "0.3.15");
        assert!(runtime.begin_check("stable").is_err());

        runtime.finish_rollback_prepare(9, vec![1, 2, 3]);
        assert_eq!(runtime.snapshot.stage, Stage::Ready);
        assert!(runtime.begin_install(Some("0.3.15"), None).is_err());
        assert!(runtime.begin_rollback_install("0.3.14").is_err());
        assert_eq!(runtime.begin_rollback_install("0.3.15"), Ok((9, vec![1, 2, 3])));
        assert_eq!(runtime.snapshot.stage, Stage::Installing);
    }

    #[test]
    fn starting_a_regular_check_clears_a_stale_prepared_rollback() {
        let mut runtime: Runtime<u8> = Runtime::new();
        runtime.begin_rollback_prepare("0.3.15").unwrap();
        runtime.finish_rollback_prepare(4, vec![5]);
        runtime.begin_check("stable").unwrap();
        assert_eq!(runtime.snapshot.operation, OperationKind::Upgrade);
        assert!(runtime.pending.is_none());
        assert!(runtime.ready.is_none());
        assert!(runtime.snapshot.next_version.is_empty());
    }
}
