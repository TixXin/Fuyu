use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::Rename;
use serde::{Deserialize, Serialize};

use crate::{
    categories::{OPTIONAL_GROUPS, SyncCategory},
    clock::is_valid_device_id,
    services::Fs,
    store::{
        LoadProblem, folder_key, load_json_typed, read_bytes_chunked, webdav_key,
        write_bytes_atomic,
    },
    webdav_proto::clean_webdav_url,
};

pub const CONFIG_FILE: &str = "sync-config.json";
pub const DEVICE_FILE: &str = "sync-device.json";
pub const STATE_DIR: &str = "sync-state";
pub const STATE_FILE: &str = "sync-state/state.json";
pub const ENCRYPTED_TARGETS_FILE: &str = "sync-encrypted.json";
pub const LAN_PEERS_FILE: &str = "sync-lan-peers.json";
pub const LOCAL_MIRROR_DIR: &str = "sync-local";
pub const STAMPS_FILE: &str = "sync-state/plugin-secrets-stamps.json";

pub const WEBDAV_PASSWORD_SECRET: &str = "webdav-password";
pub const ENCRYPTION_DATA_KEY_SECRET: &str = "encryption-data-key";

pub const UNKNOWN_KEY_ID: &str = "unknown";
pub const LAN_TARGET: &str = "lan";
const CONFIG_VERSION: u32 = 1;

pub const CHUNK_BYTES: usize = 512 * 1024;
pub const MAX_SYNC_FILE_BYTES: u64 = 16 * 1024 * 1024;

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
#[serde(default, rename_all = "camelCase")]
pub struct WebdavConfig {
    pub url: String,
    pub username: String,
}

fn default_categories() -> Vec<SyncCategory> {
    SyncCategory::DEFAULT_ON.to_vec()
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

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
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
        self.version = CONFIG_VERSION;
        self.folder = self
            .folder
            .map(|f| f.trim().replace('\\', "/"))
            .filter(|f| !f.is_empty());
        self.webdav = self.webdav.and_then(|webdav| {
            let url =
                clean_webdav_url(&webdav.url).unwrap_or_else(|_| webdav.url.trim().to_owned());
            let username = webdav.username.trim().to_owned();
            (!url.is_empty() || !username.is_empty()).then_some(WebdavConfig { url, username })
        });
        let resolved = match self.backend {
            Some(SyncBackendKind::Folder) if self.folder.is_some() => SyncBackendKind::Folder,
            Some(SyncBackendKind::Webdav)
                if self
                    .webdav
                    .as_ref()
                    .is_some_and(|w| !w.url.is_empty() && !w.username.is_empty()) =>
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
        self.backend = Some(resolved);
        if self.categories.contains(&SyncCategory::PluginSecrets) {
            self.plugin_secrets = true;
            self.categories
                .retain(|category| *category != SyncCategory::PluginSecrets);
        }
        self.categories.sort_unstable();
        self.categories.dedup();
        self.optional_groups
            .retain(|group| OPTIONAL_GROUPS.contains(&group.as_str()));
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
                    .is_some_and(|w| !w.url.is_empty() && !w.username.is_empty()) =>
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
            SyncBackendKind::Folder => self.folder.as_deref().map(folder_key),
            SyncBackendKind::Webdav => self
                .webdav
                .as_ref()
                .map(|w| webdav_key(&w.url, &w.username)),
            SyncBackendKind::Lan => Some(LAN_TARGET.into()),
        }
    }

    pub fn enabled(&self, category: SyncCategory) -> bool {
        match category {
            SyncCategory::PluginSecrets => self.plugin_secrets,
            _ => self.categories.contains(&category),
        }
    }
}

pub async fn load_config(fs: &dyn Fs) -> Result<SyncConfig, LoadProblem> {
    let loaded = load_json_typed::<SyncConfig>(fs, CONFIG_FILE).await?;
    Ok(loaded.map(SyncConfig::normalized).unwrap_or_default())
}

pub async fn save_config(fs: &dyn Fs, config: &SyncConfig) -> Result<(), String> {
    let normalized = config.clone().normalized();
    let bytes = serde_json::to_vec_pretty(&normalized).map_err(|e| e.to_string())?;
    write_bytes_atomic(fs, CONFIG_FILE, &bytes, None)
        .await
        .map_err(|e| e.message)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceFile {
    device_id: String,
    created_at: u64,
}

pub async fn load_or_create_device_id(fs: &dyn Fs, now_ms: u64) -> Result<String, LoadProblem> {
    if let Some(bytes) = read_bytes_chunked(fs, DEVICE_FILE, None).await? {
        let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        match serde_json::from_slice::<DeviceFile>(stripped) {
            Ok(file) if is_valid_device_id(&file.device_id) => return Ok(file.device_id),
            _ => {
                let aside = format!("sync-device.damaged-{now_ms}.json");
                let _ = fs
                    .rename(
                        Caller::default(),
                        Rename {
                            from: DEVICE_FILE.into(),
                            to: aside,
                            replace: true,
                        },
                    )
                    .await;
            }
        }
    }
    let mut raw = [0u8; 8];
    getrandom::fill(&mut raw)
        .map_err(|e| LoadProblem::Unreadable(format!("random device id failed: {e}")))?;
    let device_id: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let file = DeviceFile {
        device_id: device_id.clone(),
        created_at: now_ms,
    };
    let bytes = serde_json::to_vec_pretty(&file)
        .map_err(|e| LoadProblem::Unreadable(format!("encode device id failed: {e}")))?;
    write_bytes_atomic(fs, DEVICE_FILE, &bytes, None)
        .await
        .map_err(|e| LoadProblem::Unreadable(e.message))?;
    Ok(device_id)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncPhase {
    #[default]
    Off,
    Idle,
    Syncing,
    FolderMissing,
    NeedsConfirm,
    NewerVersion,
    Locked,
    Error,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EncryptionState {
    #[default]
    Off,
    Unlocked,
    Locked,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EncryptionSummary {
    pub state: EncryptionState,
    pub has_local_key: bool,
    pub key_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CategoryState {
    #[default]
    Off,
    Waiting,
    Ok,
    NotReady,
    NewerVersion,
    NeedsConfirm,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryStatus {
    pub category: SyncCategory,
    pub state: CategoryState,
    pub message: Option<String>,
    pub last_sync_at: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConfirmReason {
    ManyDeletions,
    RemoteCleared,
    EncryptionRemoved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfirm {
    pub reason: ConfirmReason,
    pub category: Option<SyncCategory>,
    pub removed: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDevice {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub app_version: String,
    pub last_sync_at: u64,
    pub this_device: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebdavSummary {
    pub url: String,
    pub username: String,
    pub has_password: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ErrorInfo {
    ConfigUnreadable,
    ConfigDamaged,
    LanPeersUnreadable,
    LanPeersDamaged,
    DeviceUnreadable,
    FolderMissing { path: String },
    BadFolder,
    WebdavUrl,
    WebdavUrlCreds,
    WebdavScheme,
    WebdavNutstoreRoot,
    WebdavNeedUser,
    WebdavNeedPass,
    WebdavAuth,
    WebdavNotFound,
    WebdavRateLimited,
    WebdavInvalidXml,
    WebdavOffline { why: String },
    WebdavStatus { status: u16 },
    PassphraseShort { min: usize },
    PassphraseMismatch,
    BadPassphrase,
    AlreadyEncrypted,
    NotEncrypted,
    CryptoInvalidMeta,
    CryptoNewer,
    NeedBackend,
    NoUnlockedKey,
    NoDownloads,
    FileTooLarge { path: String },
    SecretsFailed { why: String },
    IoFailed { why: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SyncStatus {
    pub phase: SyncPhase,
    pub backend: SyncBackendKind,
    pub folder: Option<String>,
    pub webdav: Option<WebdavSummary>,
    pub encryption: EncryptionSummary,
    pub device_id: Option<String>,
    pub last_sync_at: Option<u64>,
    pub error: Option<ErrorInfo>,
    pub confirm: Option<SyncConfirm>,
    pub categories: Vec<CategoryStatus>,
    pub optional_groups: Vec<String>,
    pub devices: Vec<SyncDevice>,
    pub skipped_files: u32,
    pub lan_peers_count: u32,
}

impl SyncStatus {
    pub fn apply_config(
        &mut self,
        config: &SyncConfig,
        has_webdav_password: bool,
        has_encryption_key: bool,
    ) {
        self.backend = config.active_backend();
        self.folder = config.folder.clone();
        self.webdav = config.webdav.as_ref().map(|w| WebdavSummary {
            url: w.url.clone(),
            username: w.username.clone(),
            has_password: has_webdav_password,
        });
        self.encryption.has_local_key = has_encryption_key;
        self.optional_groups = config.optional_groups.clone();
        if self.backend == SyncBackendKind::Off {
            self.phase = SyncPhase::Off;
            self.confirm = None;
            self.error = None;
            self.encryption.state = EncryptionState::Off;
            self.encryption.key_id = None;
        } else if self.phase == SyncPhase::Off {
            self.phase = SyncPhase::Idle;
        }
        let previous = std::mem::take(&mut self.categories);
        self.categories = SyncCategory::ALL
            .iter()
            .map(|cat| {
                let kept = previous.iter().find(|s| s.category == *cat);
                let state = match (config.enabled(*cat), kept) {
                    (false, _) => CategoryState::Off,
                    (true, Some(k)) if k.state != CategoryState::Off => k.state,
                    (true, _) => CategoryState::Waiting,
                };
                CategoryStatus {
                    category: *cat,
                    state,
                    message: kept
                        .filter(|_| state != CategoryState::Off)
                        .and_then(|k| k.message.clone()),
                    last_sync_at: kept.and_then(|k| k.last_sync_at),
                }
            })
            .collect();
    }
}
