use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub const FILE_NAME: &str = "sync-config.json";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncBackendKind {
    #[default]
    Off,
    Folder,
    Webdav,
    Lan,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebdavConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub username: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncCategory {
    Todos,
    Snippets,
    Links,
    Settings,
    Presets,
    ClipFavorites,
    PluginSecrets,
}

impl SyncCategory {
    pub const ALL: [Self; 7] = [
        Self::Todos,
        Self::Snippets,
        Self::Links,
        Self::Settings,
        Self::Presets,
        Self::ClipFavorites,
        Self::PluginSecrets,
    ];

    pub const DEFAULT_ON: [Self; 5] = [
        Self::Todos,
        Self::Snippets,
        Self::Links,
        Self::Settings,
        Self::Presets,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Todos => "todos",
            Self::Snippets => "snippets",
            Self::Links => "links",
            Self::Settings => "settings",
            Self::Presets => "presets",
            Self::ClipFavorites => "clip-favorites",
            Self::PluginSecrets => "plugin-secrets",
        }
    }

    pub fn needs_encryption(self) -> bool {
        self == Self::PluginSecrets
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfig {
    #[serde(default)]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<SyncBackendKind>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webdav: Option<WebdavConfig>,
    #[serde(default = "default_categories")]
    pub categories: Vec<SyncCategory>,
    #[serde(default)]
    pub optional_groups: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plugin_secrets: bool,
}

fn default_categories() -> Vec<SyncCategory> {
    SyncCategory::DEFAULT_ON.to_vec()
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            version: VERSION,
            backend: Some(SyncBackendKind::Off),
            folder: None,
            webdav: None,
            categories: default_categories(),
            optional_groups: Vec::new(),
            plugin_secrets: false,
        }
    }
}

impl SyncConfig {
    pub fn normalized(mut self) -> Self {
        self.version = VERSION;
        self.folder = self
            .folder
            .map(|folder| folder.trim().to_string())
            .filter(|folder| !folder.is_empty());
        self.webdav = self.webdav.and_then(|webdav| {
            let url = super::webdav::clean_webdav_url(&webdav.url)
                .unwrap_or_else(|_| webdav.url.trim().to_string());
            let username = webdav.username.trim().to_string();
            (!url.is_empty() || !username.is_empty()).then_some(WebdavConfig { url, username })
        });
        let resolved_backend = match self.backend {
            Some(SyncBackendKind::Folder) if self.folder.is_some() => SyncBackendKind::Folder,
            Some(SyncBackendKind::Webdav)
                if self
                    .webdav
                    .as_ref()
                    .is_some_and(|webdav| !webdav.url.is_empty() && !webdav.username.is_empty()) =>
            {
                SyncBackendKind::Webdav
            }
            Some(SyncBackendKind::Lan) => SyncBackendKind::Lan,
            Some(_) => SyncBackendKind::Off,
            None => {
                if self.folder.is_some() {
                    SyncBackendKind::Folder
                } else {
                    SyncBackendKind::Off
                }
            }
        };
        self.backend = Some(resolved_backend);
        if self.categories.contains(&SyncCategory::PluginSecrets) {
            self.plugin_secrets = true;
            self.categories.retain(|category| *category != SyncCategory::PluginSecrets);
        }
        self.categories.sort_unstable();
        self.categories.dedup();
        let known = &super::settings_meta::whitelist().optional_groups;
        self.optional_groups.retain(|group| known.contains_key(group));
        self.optional_groups.sort_unstable();
        self.optional_groups.dedup();
        self
    }

    pub fn active_backend(&self) -> SyncBackendKind {
        match self.backend {
            Some(SyncBackendKind::Folder) if self.folder.is_some() => SyncBackendKind::Folder,
            Some(SyncBackendKind::Webdav)
                if self
                    .webdav
                    .as_ref()
                    .is_some_and(|webdav| !webdav.url.is_empty() && !webdav.username.is_empty()) =>
            {
                SyncBackendKind::Webdav
            }
            Some(SyncBackendKind::Lan) => SyncBackendKind::Lan,
            Some(_) => SyncBackendKind::Off,
            None if self.folder.is_some() => SyncBackendKind::Folder,
            None => SyncBackendKind::Off,
        }
    }

    pub fn target_key(&self) -> Option<String> {
        match self.active_backend() {
            SyncBackendKind::Off => None,
            SyncBackendKind::Folder => self
                .folder
                .as_deref()
                .map(|folder| format!("folder:{}", normalize_folder_target(folder))),
            SyncBackendKind::Webdav => self
                .webdav
                .as_ref()
                .map(|webdav| normalize_webdav_target(&webdav.url, &webdav.username)),
            SyncBackendKind::Lan => Some("lan".into()),
        }
    }

    pub fn enabled(&self, category: SyncCategory) -> bool {
        match category {
            SyncCategory::PluginSecrets => self.plugin_secrets,
            _ => self.categories.contains(&category),
        }
    }
}

pub fn normalize_folder_target(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let bytes = trimmed.as_bytes();
    let is_windows_like = cfg!(windows)
        || trimmed.starts_with('\\')
        || trimmed.starts_with("//")
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':');
    if is_windows_like {
        let unified = trimmed.replace('\\', "/");
        let stripped = if unified
            .get(..8)
            .is_some_and(|head| head.eq_ignore_ascii_case("//?/unc/"))
        {
            format!("//{}", &unified[8..])
        } else if let Some(rest) = unified
            .strip_prefix("//?/")
            .or_else(|| unified.strip_prefix("//./"))
        {
            rest.to_string()
        } else {
            unified
        };
        let s_bytes = stripped.as_bytes();
        let (prefix, rest) = if s_bytes.len() >= 2
            && s_bytes[0].is_ascii_alphabetic()
            && s_bytes[1] == b':'
        {
            (stripped[..2].to_lowercase(), &stripped[2..])
        } else if let Some(unc_rest) = stripped.strip_prefix("//") {
            let mut parts = unc_rest.split('/').filter(|part| !part.is_empty());
            match (parts.next(), parts.next()) {
                (Some(server), Some(share)) => {
                    let mut stack: Vec<&str> = Vec::new();
                    for part in parts {
                        match part {
                            "." => {}
                            ".." => {
                                stack.pop();
                            }
                            other => stack.push(other),
                        }
                    }
                    let base = format!("//{}/{}", server.to_lowercase(), share.to_lowercase());
                    return if stack.is_empty() {
                        base
                    } else {
                        format!("{base}/{}", stack.join("/").to_lowercase())
                    };
                }
                _ => (String::from("//"), unc_rest),
            }
        } else {
            (String::new(), stripped.as_str())
        };
        let mut stack: Vec<&str> = Vec::new();
        for part in rest.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    stack.pop();
                }
                other => stack.push(other),
            }
        }
        if stack.is_empty() {
            format!("{prefix}/")
        } else {
            format!("{prefix}/{}", stack.join("/").to_lowercase())
        }
    } else {
        let mut stack: Vec<&str> = Vec::new();
        for part in trimmed.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    stack.pop();
                }
                other => stack.push(other),
            }
        }
        if trimmed.starts_with('/') {
            format!("/{}", stack.join("/").to_lowercase())
        } else {
            stack.join("/").to_lowercase()
        }
    }
}

pub fn normalize_webdav_target(url: &str, username: &str) -> String {
    let clean_user = username.trim();
    match super::webdav::normalize_webdav_url(url) {
        Ok(parsed) => format!("webdav:{}|{clean_user}", parsed.as_str()),
        Err(_) => format!("webdav:{}|{clean_user}", url.trim()),
    }
}

pub fn normalize_target_key(key: &str) -> String {
    let trimmed = key.trim();
    if let Some(folder) = trimmed.strip_prefix("folder:") {
        return format!("folder:{}", normalize_folder_target(folder));
    }
    if let Some(rest) = trimmed.strip_prefix("webdav:") {
        if let Some((url, user)) = rest.split_once('|') {
            if let Ok(parsed) = super::webdav::normalize_webdav_url(url) {
                return format!("webdav:{}|{}", parsed.as_str(), user.trim());
            }
        }
        if let Some((url, user)) = rest.rsplit_once('|') {
            return normalize_webdav_target(url, user);
        }
    }
    trimmed.to_string()
}

pub fn targets_match(left: &str, right: &str) -> bool {
    if normalize_target_key(left) == normalize_target_key(right) {
        return true;
    }
    if let (Some(left_dir), Some(right_dir)) = (
        left.trim().strip_prefix("folder:"),
        right.trim().strip_prefix("folder:"),
    ) {
        let left_canon = fs::canonicalize(left_dir.trim()).ok();
        let right_canon = fs::canonicalize(right_dir.trim()).ok();
        if let (Some(a), Some(b)) = (left_canon, right_canon) {
            if a == b {
                return true;
            }
        }
    }
    false
}

pub fn load(home: &Path) -> SyncConfig {
    fs::read(home.join(FILE_NAME))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SyncConfig>(&bytes).ok())
        .map(SyncConfig::normalized)
        .unwrap_or_default()
}

pub fn save(home: &Path, config: &SyncConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(config).map_err(|error| error.to_string())?;
    fs::create_dir_all(home).map_err(|error| format!("Could not create {}: {error}", home.display()))?;
    fuyu_base::fs_write::replace_file(&home.join(FILE_NAME), &bytes)
        .map_err(|error| format!("Could not save the sync settings: {error}"))
}
