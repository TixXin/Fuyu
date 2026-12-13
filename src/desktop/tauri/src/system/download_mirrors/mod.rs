use tauri::{AppHandle, Manager};

use crate::user_error::UserError;

pub(crate) use fuyu_kernel::system::download_mirrors::{
    apply_to_endpoints, client, current_settings, fetch, first_success, is_github, sources, strip_mirror_prefix,
    Exhausted, Failure, FailureKind, GithubMirrorSettings, Source, CONNECT_TIMEOUT, READ_TIMEOUT,
};
pub use fuyu_kernel::system::download_mirrors::{GithubMirrorsView, SaveGithubMirrorsInput};

pub(crate) fn init(app: &AppHandle) {
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else {
        return;
    };
    fuyu_kernel::system::download_mirrors::init_at(home);
}

#[tauri::command]
pub async fn get_github_mirrors() -> Result<GithubMirrorsView, UserError> {
    fuyu_kernel::system::download_mirrors::get_github_mirrors().await
}

#[tauri::command]
pub async fn save_github_mirrors(app: AppHandle, input: SaveGithubMirrorsInput) -> Result<GithubMirrorsView, UserError> {
    let fallback_home = crate::home_dir::fuyu_home(app.path()).ok();
    fuyu_kernel::system::download_mirrors::save_github_mirrors(fallback_home, input).await
}

#[tauri::command]
pub async fn probe_github_mirrors(app: AppHandle) -> Result<GithubMirrorsView, UserError> {
    let fallback_home = crate::home_dir::fuyu_home(app.path()).ok();
    fuyu_kernel::system::download_mirrors::probe_github_mirrors(
        concat!("Fuyu/", env!("CARGO_PKG_VERSION")),
        fallback_home,
    )
    .await
}

#[cfg(test)]
mod tests {
    use fuyu_kernel::system::download_mirrors::{resolve_sources, GithubMirrorSettings};

    #[test]
    fn shipped_manifest_endpoints_are_covered_by_the_mirror_pool() {
        let config: serde_json::Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
        let endpoints: Vec<String> = config["plugins"]["updater"]["endpoints"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|value| value.as_str().map(str::to_string))
            .collect();
        let github: Vec<String> = endpoints.iter().filter(|url| !url.starts_with("https://fuyu.tix.xin/")).cloned().collect();
        let pool: Vec<String> = resolve_sources(&github[0], &GithubMirrorSettings::default())
            .into_iter()
            .map(|source| source.url)
            .collect();
        for shipped in &github {
            assert!(pool.contains(shipped), "shipped endpoint {shipped} must remain in mirror pool");
        }
    }
}
