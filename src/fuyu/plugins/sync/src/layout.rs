use crate::map::SortedMap;

use serde::{
    Deserialize, Serialize,
    de::{DeserializeOwned, Deserializer, Error as _, MapAccess, Visitor},
    ser::{SerializeMap, Serializer},
};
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

#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub schema_version: u32,
    pub app: String,
    pub created_at: u64,
    pub encryption: Option<EncryptionMeta>,
    pub extra: SortedMap<String, Value>,
}

impl Serialize for Meta {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("schemaVersion", &self.schema_version)?;
        map.serialize_entry("app", &self.app)?;
        map.serialize_entry("createdAt", &self.created_at)?;
        if let Some(encryption) = &self.encryption {
            map.serialize_entry("encryption", encryption)?;
        }
        for (key, value) in &self.extra {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Meta {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MetaFields)
    }
}

struct MetaFields;

impl<'de> Visitor<'de> for MetaFields {
    type Value = Meta;

    fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        out.write_str("the sync header")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Meta, A::Error> {
        let (mut version, mut app, mut created, mut encryption) = (None, None, 0, None);
        let mut extra = SortedMap::new();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "schemaVersion" => version = Some(map.next_value()?),
                "app" => app = Some(map.next_value()?),
                "createdAt" => created = map.next_value()?,
                "encryption" => encryption = map.next_value()?,
                _ => {
                    extra.insert(key, map.next_value::<Value>()?);
                }
            }
        }
        Ok(Meta {
            schema_version: version.ok_or_else(|| A::Error::missing_field("schemaVersion"))?,
            app: app.ok_or_else(|| A::Error::missing_field("app"))?,
            created_at: created,
            encryption,
            extra,
        })
    }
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
    #[serde(default)]
    pub entries: SortedMap<String, Entry>,
    #[serde(default)]
    pub tombstones: SortedMap<String, Hlc>,
    #[serde(default, skip_serializing_if = "SortedMap::is_empty")]
    pub notes: SortedMap<String, Note>,
}

impl DocFile {
    pub fn into_doc(self) -> Doc {
        Doc {
            entries: self.entries,
            tombstones: self.tombstones,
            notes: self.notes,
        }
    }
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
    let mut bytes = pretty(value).map_err(|error| format!("Could not encode sync data: {error}"))?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub fn pretty(value: &impl Serialize) -> Result<Vec<u8>, serde_json::Error> {
    Ok(spread(&serde_json::to_vec(value)?))
}

fn spread(compact: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(compact.len() * 2);
    let (mut depth, mut in_text, mut escaped) = (0, false, false);
    let line = |out: &mut Vec<u8>, depth: usize| {
        out.push(b'\n');
        out.resize(out.len() + 2 * depth, b' ');
    };
    for (at, &byte) in compact.iter().enumerate() {
        if in_text {
            out.push(byte);
            (in_text, escaped) = (escaped || byte != b'"', !escaped && byte == b'\\');
            continue;
        }
        match byte {
            b'{' | b'[' => {
                out.push(byte);
                depth += 1;
                if !matches!(compact.get(at + 1), Some(b'}' | b']')) {
                    line(&mut out, depth);
                }
            }
            b'}' | b']' => {
                depth -= 1;
                if !matches!(out.last(), Some(b'{' | b'[')) {
                    line(&mut out, depth);
                }
                out.push(byte);
            }
            b',' => {
                out.push(byte);
                line(&mut out, depth);
            }
            b':' => out.extend_from_slice(b": "),
            _ => {
                in_text = byte == b'"';
                out.push(byte);
            }
        }
    }
    out
}

pub fn parse<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(stripped).map_err(|error| error.to_string())?;
    serde_json::from_str(text).map_err(|error| error.to_string())
}

pub fn decode_plain(path: &str, bytes: &[u8]) -> Result<Value, String> {
    parse(bytes).map_err(|error| format!("{path} is not readable: {error}"))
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
) -> Result<Vec<u8>, String> {
    match cipher {
        Cipher::Plain => {
            if decode_plain(path, bytes)?.get("fuyuEncrypted").is_some() {
                return Err(format!(
                    "{path} is encrypted, while sync is reading in cleartext mode."
                ));
            }
            Ok(bytes.to_vec())
        }
        Cipher::Encrypted(key) => {
            let plain = keys.open(key, path, bytes).await?;
            decode_plain(path, &plain)?;
            Ok(plain)
        }
    }
}

pub fn peek_schema_version(bytes: &[u8]) -> Option<u64> {
    parse::<Value>(bytes)
        .ok()
        .and_then(|value| value.get("schemaVersion").and_then(Value::as_u64))
}

pub fn is_sealed(bytes: &[u8]) -> bool {
    decode_plain("", bytes).is_ok_and(|value| value.get("fuyuEncrypted").is_some())
}
