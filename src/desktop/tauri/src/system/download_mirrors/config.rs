use std::{
    collections::HashMap,
    fs,
    path::Path,
};

use serde::{Deserialize, Serialize};

pub(crate) const FILE_NAME: &str = "github-mirrors.json";
pub(crate) const DIRECT: &str = "GitHub";
pub(crate) const SITE: &str = "fuyu.tix.xin";
pub(crate) const MIRROR_PREFIXES: [&str; 5] = [
    "https://gh-proxy.org/",
    "https://gh-proxy.com/",
    "https://ghproxy.net/",
    "https://ghfast.top/",
    "https://hk.gh-proxy.org/",
];
const GITHUB_HOSTS: [&str; 5] = [
    "github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "codeload.github.com",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub name: &'static str,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MirrorMode {
    #[default]
    Auto,
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorProbeResult {
    pub id: String,
    pub ok: bool,
    pub latency_ms: Option<u64>,
    pub status: Option<u16>,
    pub error: Option<String>,
    pub checked_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubMirrorSettings {
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub mode: MirrorMode,
    #[serde(default)]
    pub fixed_id: Option<String>,
    #[serde(default)]
    pub probed: Vec<MirrorProbeResult>,
}

fn default_enabled() -> bool {
    true
}

impl Default for GithubMirrorSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: MirrorMode::Auto,
            fixed_id: None,
            probed: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveGithubMirrorsInput {
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub mode: MirrorMode,
    #[serde(default)]
    pub fixed_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubMirrorSiteView {
    pub id: &'static str,
    pub prefix: &'static str,
    pub direct: bool,
    pub ok: Option<bool>,
    pub latency_ms: Option<u64>,
    pub status: Option<u16>,
    pub error: Option<String>,
    pub checked_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubMirrorsView {
    pub enabled: bool,
    pub mode: MirrorMode,
    pub fixed_id: Option<String>,
    pub order: Vec<&'static str>,
    pub sites: Vec<GithubMirrorSiteView>,
}

pub(crate) fn mirror_name(prefix: &'static str) -> &'static str {
    prefix.trim_start_matches("https://").trim_end_matches('/')
}

pub(crate) fn prefix_for_id(id: &str) -> Option<&'static str> {
    if id == DIRECT {
        return Some("");
    }
    MIRROR_PREFIXES.iter().copied().find(|prefix| mirror_name(prefix) == id)
}

pub(crate) fn static_id(id: &str) -> Option<&'static str> {
    if id == DIRECT {
        return Some(DIRECT);
    }
    MIRROR_PREFIXES.iter().copied().map(mirror_name).find(|&name| name == id)
}

pub(crate) fn https_host(url: &str) -> Option<String> {
    reqwest::Url::parse(url)
        .ok()
        .filter(|parsed| parsed.scheme() == "https")
        .and_then(|parsed| parsed.host_str().map(str::to_ascii_lowercase))
}

pub(crate) fn is_github(url: &str) -> bool {
    https_host(url).is_some_and(|host| GITHUB_HOSTS.contains(&host.as_str()))
}

pub(crate) fn strip_mirror_prefix(url: &str) -> &str {
    for prefix in MIRROR_PREFIXES {
        if let Some(rest) = url.strip_prefix(prefix) {
            if is_github(rest) {
                return rest;
            }
        }
    }
    url
}

pub(crate) fn normalize_settings(mut settings: GithubMirrorSettings) -> GithubMirrorSettings {
    settings.fixed_id = settings.fixed_id.as_deref().and_then(static_id).map(str::to_owned);
    if settings.mode == MirrorMode::Fixed && settings.fixed_id.is_none() {
        settings.fixed_id = Some(mirror_name(MIRROR_PREFIXES[0]).to_owned());
    }
    let mut deduped = Vec::new();
    for entry in settings.probed {
        let Some(canonical) = static_id(&entry.id) else {
            continue;
        };
        if deduped.iter().any(|seen: &MirrorProbeResult| seen.id == canonical) {
            continue;
        }
        deduped.push(MirrorProbeResult { id: canonical.to_owned(), ..entry });
    }
    settings.probed = deduped;
    settings
}

pub(crate) fn ordered_ids(settings: &GithubMirrorSettings) -> Vec<&'static str> {
    if !settings.enabled {
        return vec![DIRECT];
    }
    let mut all: Vec<(&'static str, usize)> = Vec::with_capacity(1 + MIRROR_PREFIXES.len());
    all.push((DIRECT, 0));
    for (index, prefix) in MIRROR_PREFIXES.iter().enumerate() {
        all.push((mirror_name(prefix), index + 1));
    }
    let probe_map: HashMap<&str, &MirrorProbeResult> = settings
        .probed
        .iter()
        .map(|entry| (entry.id.as_str(), entry))
        .collect();
    if !probe_map.is_empty() {
        all.sort_by_key(|(id, default_index)| match probe_map.get(id) {
            Some(result) if result.ok => (0_u8, result.latency_ms.unwrap_or(u64::MAX), *default_index),
            None => (1_u8, 0_u64, *default_index),
            Some(_) => (2_u8, u64::MAX, *default_index),
        });
    }
    let mut ids: Vec<&'static str> = all.into_iter().map(|(id, _)| id).collect();
    if settings.mode == MirrorMode::Fixed {
        if let Some(fixed) = settings.fixed_id.as_deref().and_then(static_id) {
            ids.retain(|&id| id != fixed);
            ids.insert(0, fixed);
        }
    }
    ids
}

pub(crate) fn resolve_sources(url: &str, settings: &GithubMirrorSettings) -> Vec<Source> {
    if !is_github(url) {
        let name = if https_host(url).as_deref() == Some(SITE) { SITE } else { DIRECT };
        return vec![Source { name, url: url.to_string() }];
    }
    ordered_ids(settings)
        .into_iter()
        .filter_map(|id| {
            let prefix = prefix_for_id(id)?;
            let target = if prefix.is_empty() { url.to_string() } else { format!("{prefix}{url}") };
            Some(Source { name: id, url: target })
        })
        .collect()
}

pub(crate) fn build_view(settings: &GithubMirrorSettings) -> GithubMirrorsView {
    let probe_map: HashMap<&str, &MirrorProbeResult> = settings
        .probed
        .iter()
        .map(|entry| (entry.id.as_str(), entry))
        .collect();
    let order = ordered_ids(settings);
    let mut site_ids: Vec<&'static str> = Vec::with_capacity(1 + MIRROR_PREFIXES.len());
    for &id in &order {
        if !site_ids.contains(&id) {
            site_ids.push(id);
        }
    }
    if !site_ids.contains(&DIRECT) {
        site_ids.push(DIRECT);
    }
    for prefix in MIRROR_PREFIXES {
        let id = mirror_name(prefix);
        if !site_ids.contains(&id) {
            site_ids.push(id);
        }
    }
    let sites = site_ids
        .into_iter()
        .map(|id| {
            let probe = probe_map.get(id).copied();
            GithubMirrorSiteView {
                id,
                prefix: prefix_for_id(id).unwrap_or(""),
                direct: id == DIRECT,
                ok: probe.map(|entry| entry.ok),
                latency_ms: probe.and_then(|entry| entry.latency_ms),
                status: probe.and_then(|entry| entry.status),
                error: probe.and_then(|entry| entry.error.clone()),
                checked_at: probe.map(|entry| entry.checked_at),
            }
        })
        .collect();
    GithubMirrorsView {
        enabled: settings.enabled,
        mode: settings.mode,
        fixed_id: settings.fixed_id.clone(),
        order,
        sites,
    }
}

pub(crate) fn load_file(path: &Path) -> GithubMirrorSettings {
    let Ok(raw) = fs::read_to_string(path) else {
        return GithubMirrorSettings::default();
    };
    let Ok(parsed) = serde_json::from_str::<GithubMirrorSettings>(&raw) else {
        return GithubMirrorSettings::default();
    };
    normalize_settings(parsed)
}

pub(crate) fn save_file(path: &Path, settings: &GithubMirrorSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("Could not create mirror config folder: {error}"))?;
    }
    let bytes = serde_json::to_vec_pretty(settings).map_err(|error| format!("Could not serialize mirror settings: {error}"))?;
    crate::fs_write::replace_file(path, &bytes).map_err(|error| format!("Could not save mirror settings: {error}"))
}
