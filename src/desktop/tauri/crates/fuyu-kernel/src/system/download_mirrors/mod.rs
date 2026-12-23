pub mod config;
pub mod probe;
pub mod race;
#[cfg(test)]
mod tests;

use std::{
    future::Future,
    path::PathBuf,
    sync::{Mutex, OnceLock, PoisonError},
    time::Duration,
};

use fuyu_base::user_error::UserError;
use reqwest::Url;

pub use config::{
    build_view, is_github, load_file, normalize_settings, resolve_sources, save_file, strip_mirror_prefix,
    GithubMirrorSettings, GithubMirrorsView, MirrorMode, MirrorProbeResult, SaveGithubMirrorsInput, Source, FILE_NAME,
};

pub use race::{claim_body, fetch_alone, hedging, race, Lane};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const READ_TIMEOUT: Duration = Duration::from_secs(30);

struct MirrorState {
    file_path: Option<PathBuf>,
    settings: GithubMirrorSettings,
}

static STATE: OnceLock<Mutex<MirrorState>> = OnceLock::new();

fn state() -> &'static Mutex<MirrorState> {
    STATE.get_or_init(|| {
        Mutex::new(MirrorState {
            file_path: None,
            settings: GithubMirrorSettings::default(),
        })
    })
}

pub fn init_at(home: PathBuf) {
    let path = home.join(FILE_NAME);
    let loaded = load_file(&path);
    let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    guard.file_path = Some(path);
    guard.settings = loaded;
}

pub fn current_settings() -> GithubMirrorSettings {
    state().lock().unwrap_or_else(PoisonError::into_inner).settings.clone()
}

fn persist_path(fallback_home: Option<PathBuf>) -> Result<PathBuf, String> {
    let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(path) = guard.file_path.clone() {
        return Ok(path);
    }
    drop(guard);
    let home = fallback_home.ok_or_else(|| "Could not locate the data folder.".to_string())?;
    let path = home.join(FILE_NAME);
    state().lock().unwrap_or_else(PoisonError::into_inner).file_path = Some(path.clone());
    Ok(path)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FailureKind {
    Unreachable,
    Timeout,
    Status,
    TooLarge,
    Invalid,
    Storage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
}

impl Failure {
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }

    pub fn from_reqwest(error: &reqwest::Error) -> Self {
        let kind = if error.is_timeout() {
            FailureKind::Timeout
        } else if error.status().is_some() {
            FailureKind::Status
        } else {
            FailureKind::Unreachable
        };
        Self::new(kind, error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exhausted {
    pub attempts: Vec<(&'static str, Failure)>,
}

impl Exhausted {
    pub fn kind(&self) -> FailureKind {
        self.attempts.iter().map(|(_, failure)| failure.kind).max().unwrap_or(FailureKind::Unreachable)
    }

    pub fn tried(&self) -> String {
        self.attempts.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
    }

    pub fn summary(&self) -> String {
        self.attempts
            .iter()
            .map(|(name, failure)| format!("{name}: {}", failure.message))
            .collect::<Vec<_>>()
            .join("; ")
    }

    pub fn to_user_error(&self, what: &str) -> UserError {
        let error = match self.kind() {
            FailureKind::Unreachable => UserError::new("download.unreachable", format!("Could not reach any download source for {what}.")),
            FailureKind::Timeout => UserError::new("download.timeout", format!("Downloading {what} timed out on every source.")),
            FailureKind::Invalid => UserError::new("download.checksum", format!("The downloaded {what} did not pass verification.")),
            FailureKind::Storage => UserError::new("download.storage", format!("Could not save {what} to disk.")),
            FailureKind::Status | FailureKind::TooLarge => UserError::new("download.failed", format!("Downloading {what} failed on every source.")),
        };
        error.arg("what", what).arg("tried", self.tried()).detail(self.summary())
    }
}

pub fn sources(url: &str) -> Vec<Source> {
    resolve_sources(url, &current_settings())
}

pub fn apply_to_endpoints(configured: &[Url], settings: &GithubMirrorSettings) -> Vec<Url> {
    let mut expanded = Vec::new();
    let mut seen_github = Vec::new();
    for endpoint in configured {
        let raw = strip_mirror_prefix(endpoint.as_str());
        if is_github(raw) {
            if seen_github.iter().any(|known| known == raw) {
                continue;
            }
            seen_github.push(raw.to_owned());
            for source in resolve_sources(raw, settings) {
                if let Ok(parsed) = Url::parse(&source.url) {
                    if !expanded.contains(&parsed) {
                        expanded.push(parsed);
                    }
                }
            }
        } else if !expanded.contains(endpoint) {
            expanded.push(endpoint.clone());
        }
    }
    expanded
}

pub async fn first_success<T, F, Fut>(url: &str, attempt: F) -> Result<(T, &'static str), Exhausted>
where
    F: FnMut(Source) -> Fut,
    Fut: Future<Output = Result<T, Failure>>,
{
    first_success_of(sources(url), attempt).await
}

pub async fn first_success_of<T, F, Fut>(sources: Vec<Source>, mut attempt: F) -> Result<(T, &'static str), Exhausted>
where
    F: FnMut(Source) -> Fut,
    Fut: Future<Output = Result<T, Failure>>,
{
    let mut attempts = Vec::new();
    for source in sources {
        let name = source.name;
        match attempt(source).await {
            Ok(value) => return Ok((value, name)),
            Err(failure) => attempts.push((name, failure)),
        }
    }
    Err(Exhausted { attempts })
}

pub fn client(user_agent: &str, total: Duration) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .timeout(total)
        .user_agent(user_agent);
    if let Some(proxy) = super::proxy::reqwest_proxy().map_err(|error| error.to_string())? {
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|error| format!("Could not create the HTTP client: {error}"))
}

pub async fn fetch(client: &reqwest::Client, url: &str, limit: u64) -> Result<Option<Vec<u8>>, Failure> {
    read(client.get(url), limit).await
}

pub async fn read(request: reqwest::RequestBuilder, limit: u64) -> Result<Option<Vec<u8>>, Failure> {
    let response = request.send().await.map_err(|error| Failure::from_reqwest(&error))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(Failure::new(FailureKind::Status, format!("answered {}", response.status())));
    }
    if response.content_length().is_some_and(|length| length > limit) {
        return Err(Failure::new(FailureKind::TooLarge, format!("larger than {limit} bytes")));
    }
    let bytes = response.bytes().await.map_err(|error| Failure::from_reqwest(&error))?;
    if bytes.len() as u64 > limit {
        return Err(Failure::new(FailureKind::TooLarge, format!("larger than {limit} bytes")));
    }
    Ok(Some(bytes.to_vec()))
}

pub async fn get_github_mirrors() -> Result<GithubMirrorsView, UserError> {
    Ok(build_view(&current_settings()))
}

pub async fn save_github_mirrors(
    fallback_home: Option<PathBuf>,
    input: SaveGithubMirrorsInput,
) -> Result<GithubMirrorsView, UserError> {
    let path = persist_path(fallback_home).map_err(UserError::from)?;
    tokio::task::spawn_blocking(move || -> Result<GithubMirrorsView, UserError> {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        let next = normalize_settings(GithubMirrorSettings {
            enabled: input.enabled,
            mode: input.mode,
            fixed_id: input.fixed_id,
            probed: guard.settings.probed.clone(),
        });
        save_file(&path, &next).map_err(UserError::from)?;
        guard.settings = next.clone();
        Ok(build_view(&next))
    })
    .await
    .map_err(|error| UserError::from(error.to_string()))?
}

pub async fn probe_github_mirrors(
    user_agent: &str,
    fallback_home: Option<PathBuf>,
) -> Result<GithubMirrorsView, UserError> {
    let probed = probe::probe_all(user_agent).await.map_err(UserError::from)?;
    let path = persist_path(fallback_home).map_err(UserError::from)?;
    tokio::task::spawn_blocking(move || -> Result<GithubMirrorsView, UserError> {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        let next = normalize_settings(GithubMirrorSettings {
            probed,
            ..guard.settings.clone()
        });
        save_file(&path, &next).map_err(UserError::from)?;
        guard.settings = next.clone();
        Ok(build_view(&next))
    })
    .await
    .map_err(|error| UserError::from(error.to_string()))?
}
