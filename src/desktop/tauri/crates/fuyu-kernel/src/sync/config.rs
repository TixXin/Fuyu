use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

use fuyu_base::user_error::UserError;

use super::stored_file::{self, LoadError};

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
                .map(super::target::folder_key),
            SyncBackendKind::Webdav => self
                .webdav
                .as_ref()
                .map(|webdav| super::target::webdav_key(&webdav.url, &webdav.username)),
            SyncBackendKind::Lan => Some(super::base::LAN_TARGET.into()),
        }
    }

    pub fn enabled(&self, category: SyncCategory) -> bool {
        match category {
            SyncCategory::PluginSecrets => self.plugin_secrets,
            _ => self.categories.contains(&category),
        }
    }
}

pub fn load(home: &Path) -> Result<SyncConfig, LoadError> {
    let stored = stored_file::load::<SyncConfig>(&home.join(FILE_NAME))?;
    Ok(stored.map(SyncConfig::normalized).unwrap_or_default())
}

pub fn load_to_change(home: &Path) -> Result<SyncConfig, UserError> {
    match load(home) {
        Err(LoadError::Damaged(_)) => Ok(SyncConfig::default()),
        loaded => loaded.map_err(load_failed),
    }
}

pub fn keep_damaged(home: &Path) -> Result<(), String> {
    match load(home) {
        Err(LoadError::Damaged(_)) => crate::todos::recovery::set_aside(&home.join(FILE_NAME)).map(|_| ()),
        _ => Ok(()),
    }
}

pub fn load_failed(error: LoadError) -> UserError {
    match error {
        LoadError::Unreadable(why) => UserError::new("sync.configUnreadable", "The sync settings can't be read right now, so nothing is synced; Fuyu tries again in a few minutes.").detail(why),
        LoadError::Damaged(why) => UserError::new("sync.configDamaged", "The sync settings can't be understood, so sync has stopped. Set up sync again to go on.").detail(why),
    }
}

pub fn save(home: &Path, config: &SyncConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(config).map_err(|error| error.to_string())?;
    fs::create_dir_all(home).map_err(|error| format!("Could not create {}: {error}", home.display()))?;
    fuyu_base::fs_write::replace_file_durably(&home.join(FILE_NAME), &bytes)
        .map_err(|error| format!("Could not save the sync settings: {error}"))
}
