use crate::map::SortedMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    clock::Hlc,
    crypto::{DataKey, EncryptionMeta, Keys},
};

pub const SCHEMA_VERSION: u32 = 1;
pub const APP: &str = "fuyu";
pub const META_FILE: &str = "fuyu-sync/meta.json";
pub const DEVICES_DIR: &str = "fuyu-sync/devices";
const DEVICE_FILE: &str = "device.json";

pub fn category_path(device: &str, remote_category_name: &str) -> String {
    format!("{DEVICES_DIR}/{device}/{remote_category_name}.json")
}

pub fn device_info_path(device: &str) -> String {
    format!("{DEVICES_DIR}/{device}/{DEVICE_FILE}")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub schema_version: u32,
    pub app: String,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encryption: Option<EncryptionMeta>,
    #[serde(flatten)]
    pub extra: SortedMap<String, Value>,
}

impl Meta {
    pub fn new(now_ms: u64) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            app: APP.into(),
            created_at: now_ms,
            encryption: None,
            extra: SortedMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub value: Value,
    pub updated_at: Hlc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub text: String,
    pub updated_at: Hlc,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Doc {
    #[serde(default)]
    pub entries: SortedMap<String, Entry>,
    #[serde(default)]
    pub tombstones: SortedMap<String, Hlc>,
    #[serde(default, skip_serializing_if = "SortedMap::is_empty")]
    pub notes: SortedMap<String, Note>,
}

impl Doc {
    pub fn stamps(&self) -> impl Iterator<Item = &Hlc> {
        self.entries
            .values()
            .map(|entry| &entry.updated_at)
            .chain(self.tombstones.values())
            .chain(self.notes.values().map(|note| &note.updated_at))
    }

    pub fn put(&mut self, id: impl Into<String>, value: Value, updated_at: Hlc) {
        let id = id.into();
        if self
            .entries
            .get(&id)
            .is_some_and(|kept| kept.updated_at >= updated_at)
        {
            return;
        }
        self.entries.insert(id, Entry { value, updated_at });
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocFile {
    pub schema_version: u32,
    pub category: String,
    pub device_id: String,
    #[serde(default)]
    pub written_at: u64,
    #[serde(flatten)]
    pub doc: Doc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub device_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub last_sync_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older_until: Option<Value>,
}

pub fn schema_version(value: &Value) -> u64 {
    value
        .get("schemaVersion")
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Cipher {
    #[default]
    Plain,
    Encrypted(DataKey),
}

pub fn encode_plain(value: &impl Serialize) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("Could not encode sync data: {error}"))?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub fn decode_plain(path: &str, bytes: &[u8]) -> Result<Value, String> {
    let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    serde_json::from_slice(stripped).map_err(|error| format!("{path} is not readable: {error}"))
}

pub async fn encode(
    path: &str,
    version: u32,
    value: &impl Serialize,
    cipher: &Cipher,
    keys: &Keys,
) -> Result<Vec<u8>, String> {
    let plain = encode_plain(value)?;
    match cipher {
        Cipher::Plain => Ok(plain),
        Cipher::Encrypted(key) => keys.seal(key, path, version, &plain).await,
    }
}

pub async fn decode(
    path: &str,
    bytes: &[u8],
    cipher: &Cipher,
    keys: &Keys,
) -> Result<Value, String> {
    match cipher {
        Cipher::Plain => {
            let value = decode_plain(path, bytes)?;
            if value.get("fuyuEncrypted").is_some() {
                return Err(format!(
                    "{path} is encrypted, while sync is reading in cleartext mode."
                ));
            }
            Ok(value)
        }
        Cipher::Encrypted(key) => {
            let plain = keys.open(key, path, bytes).await?;
            decode_plain(path, &plain)
        }
    }
}

pub fn peek_schema_version(bytes: &[u8]) -> Option<u64> {
    let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    serde_json::from_slice::<Value>(stripped)
        .ok()
        .and_then(|value| value.get("schemaVersion").and_then(Value::as_u64))
}

pub fn is_sealed(bytes: &[u8]) -> bool {
    decode_plain("", bytes).is_ok_and(|value| value.get("fuyuEncrypted").is_some())
}
