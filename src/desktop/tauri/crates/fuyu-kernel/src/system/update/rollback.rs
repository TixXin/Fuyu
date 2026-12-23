use std::future::Future;

use reqwest::Url;
use semver::Version;

use fuyu_base::user_error::UserError;

use super::channel::STABLE_MANIFEST;
use crate::system::download_mirrors;

pub const MIN_ROLLBACK_VERSION: &str = "0.3.11";

fn invalid_target(version: &str) -> UserError {
    UserError::new(
        "updater.rollbackInvalid",
        "This version cannot be rolled back to from the current island.",
    )
    .arg("version", version)
}

pub fn unavailable_target(version: &str) -> UserError {
    UserError::new(
        "updater.rollbackUnavailable",
        "No signed installer for this platform was found for the selected version.",
    )
    .arg("version", version)
}

pub fn validate_rollback_target(current: &str, target: &str) -> Result<Version, UserError> {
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

pub fn rollback_endpoints(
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

pub enum ManifestAnswer<T> {
    Found(T),
    Missing,
    Failed(String),
}

pub async fn first_manifest<T, F, Fut>(endpoints: Vec<Url>, target: &Version, mut ask: F) -> Result<T, UserError>
where
    F: FnMut(Url) -> Fut,
    Fut: Future<Output = ManifestAnswer<T>>,
{
    let mut missing = false;
    let mut errors = Vec::new();
    for endpoint in endpoints {
        let host = endpoint.host_str().unwrap_or_default().to_owned();
        let official = download_mirrors::is_github(endpoint.as_str());
        match ask(endpoint).await {
            ManifestAnswer::Found(found) => return Ok(found),
            ManifestAnswer::Missing if official => missing = true,
            ManifestAnswer::Missing => errors.push(format!("{host}: no manifest for {target}")),
            ManifestAnswer::Failed(error) => errors.push(format!("{host}: {error}")),
        }
    }
    if missing || errors.is_empty() {
        Err(unavailable_target(&target.to_string()))
    } else {
        Err(UserError::from(errors.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::update::{
        runtime::{OperationKind, Runtime, Stage},
        staged::StagedPackage,
    };
    use sha2::{Digest, Sha256};

    fn make_staged(label: &str, bytes: &[u8]) -> (StagedPackage, std::path::PathBuf) {
        let mut rand = [0u8; 4];
        getrandom::fill(&mut rand).unwrap();
        let suffix = u32::from_le_bytes(rand);
        let path = std::env::temp_dir().join(format!(
            "fuyu-rollback-test-{label}-{}-{suffix}.part",
            std::process::id()
        ));
        std::fs::write(&path, bytes).unwrap();
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        (StagedPackage::new(path.clone(), bytes.len() as u64, digest), path)
    }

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
            "https://gh-proxy.org/https://github.com/TixXin/fuyu/releases/latest/download/latest.json",
        ]);
        let target = Version::parse("0.3.15").unwrap();
        let endpoints = rollback_endpoints(&configured, &target, &download_mirrors::GithubMirrorSettings::default()).unwrap();
        assert!(endpoints
            .iter()
            .any(|url| url.as_str() == "https://github.com/TixXin/fuyu/releases/download/v0.3.15/latest.json"));
        assert!(endpoints.iter().all(|url| url.as_str().ends_with("/releases/download/v0.3.15/latest.json")));
    }

    fn ask_all(answers: Vec<ManifestAnswer<&'static str>>) -> (Result<&'static str, UserError>, usize) {
        let endpoints: Vec<Url> = (0..answers.len())
            .map(|index| Url::parse(["https://github.com/o/r", "https://m1.example", "https://m2.example", "https://m3.example", "https://m4.example"][index]).unwrap())
            .collect();
        let target = Version::parse("0.3.15").unwrap();
        let mut left = answers.into_iter();
        let mut asked = 0;
        let result = tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(first_manifest(
            endpoints,
            &target,
            |_| {
                asked += 1;
                std::future::ready(left.next().unwrap())
            },
        ));
        (result, asked)
    }

    #[test]
    fn a_source_without_a_usable_manifest_hands_over_to_the_next_one() {
        use ManifestAnswer::{Failed, Found, Missing};
        let (found, asked) = ask_all(vec![Failed("timed out".into()), Failed("not JSON".into()), Missing, Found("0.3.15"), Found("late")]);
        assert_eq!(found.unwrap(), "0.3.15");
        assert_eq!(asked, 4);
    }

    #[test]
    fn a_missing_version_and_unreachable_sources_are_told_apart() {
        use ManifestAnswer::{Failed, Missing};
        let (absent, asked) = ask_all(vec![Missing, Failed("not JSON".into())]);
        assert_eq!((absent.unwrap_err().code(), asked), ("updater.rollbackUnavailable", 2));
        let (down, _) = ask_all(vec![Failed("timed out".into()), Missing]);
        let down = down.unwrap_err();
        assert_ne!(down.code(), "updater.rollbackUnavailable");
        assert!(down.to_string().contains("github.com: timed out; m1.example: no manifest for 0.3.15"), "{down}");
    }

    #[test]
    fn rollback_runtime_isolates_prepared_package_from_upgrade_flow() {
        let mut runtime: Runtime<u8> = Runtime::new();
        runtime.begin_rollback_prepare("0.3.15").unwrap();
        assert_eq!(runtime.snapshot.operation, OperationKind::Rollback);
        assert_eq!(runtime.snapshot.stage, Stage::Downloading);
        assert_eq!(runtime.snapshot.next_version, "0.3.15");
        assert!(runtime.begin_check("stable").is_err());

        let (staged, path) = make_staged("isolate", &[1, 2, 3]);
        runtime.finish_rollback_prepare(9, staged);
        assert_eq!(runtime.snapshot.stage, Stage::Ready);
        assert!(runtime.begin_install(Some("0.3.15"), None).is_err());
        assert!(runtime.begin_rollback_install("0.3.14").is_err());
        let (update, taken) = runtime.begin_rollback_install("0.3.15").unwrap();
        assert_eq!(update, 9);
        assert_eq!(taken.read_verified().unwrap(), vec![1, 2, 3]);
        assert_eq!(runtime.snapshot.stage, Stage::Installing);
        drop(taken);
        assert!(!path.exists());
    }

    #[test]
    fn starting_a_regular_check_clears_a_stale_prepared_rollback() {
        let mut runtime: Runtime<u8> = Runtime::new();
        runtime.begin_rollback_prepare("0.3.15").unwrap();
        let (staged, path) = make_staged("clear", &[5]);
        runtime.finish_rollback_prepare(4, staged);
        assert!(path.is_file());
        runtime.begin_check("stable").unwrap();
        assert_eq!(runtime.snapshot.operation, OperationKind::Upgrade);
        assert!(runtime.pending.is_none());
        assert!(runtime.ready.is_none());
        assert!(runtime.snapshot.next_version.is_empty());
        assert!(!path.exists());
    }
}
