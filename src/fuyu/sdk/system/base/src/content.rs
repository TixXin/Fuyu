use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A short run of bytes, sent as a base64 string.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl Bytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// 解开裸 Base64 或剪贴板图片的 inline 字段。
    pub fn from_base64(text: &str) -> Result<Self, fuyu_api::Failure> {
        STANDARD.decode(text).map(Self).map_err(|e| fuyu_api::Failure::new(fuyu_api::Failure::BAD_PARAMS, e.to_string()))
    }

    pub fn base64(&self) -> String {
        STANDARD.encode(&self.0)
    }
}

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.base64())
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text).map(Bytes).map_err(de::Error::custom)
    }
}

/// Something to write: `{"text": "..."}`, `{"bytes": "<base64>"}` or `{"blob": 7}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Content {
    /// Text, written as UTF-8.
    Text(String),
    /// A short run of bytes.
    Bytes(Bytes),
    /// The id of a blob the main program holds for this plugin.
    Blob(u64),
}

impl Content {
    /// 读到内存。限额按原始字节算，不释放借来的 blob。
    pub async fn read_bytes(self, blob: &dyn crate::blob::Blob, limit: u64) -> Result<Bytes, fuyu_api::Failure> {
        let bytes = match self {
            Self::Text(text) => Bytes(text.into_bytes()),
            Self::Bytes(bytes) => bytes,
            Self::Blob(id) => return crate::blob::read_bytes(blob, id, limit).await,
        };
        if bytes.0.len() as u64 > limit {
            return Err(fuyu_api::Failure::new(fuyu_api::Failure::TOO_LARGE, "content exceeds read limit"));
        }
        Ok(bytes)
    }
}
