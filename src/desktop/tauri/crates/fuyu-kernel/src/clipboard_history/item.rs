use serde::{Deserialize, Serialize};

use super::settings::ClipboardSource;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardHistoryItemKind {
    Files,
    Text,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistoryItem {
    pub id: String,
    pub kind: ClipboardHistoryItemKind,
    pub hash: String,
    pub created_at: i64,
    pub copied_at: i64,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub note: String,
    pub preview: String,
    pub text: Option<String>,
    pub image: Option<ClipboardHistoryImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_image: Option<ClipboardFileImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ClipboardSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocr_text: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub masked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_order: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_sync: bool,
    #[serde(default, deserialize_with = "crate::sync::clock::lenient", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<crate::sync::clock::Hlc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistoryImage {
    pub width: usize,
    pub height: usize,
    pub byte_size: u64,
    pub original_path: String,
    pub thumbnail_path: String,
    pub thumbnail_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardFileImage {
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
    pub thumbnail_data_url: String,
}


impl ClipboardHistoryItem {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn is_favorite(&self) -> bool {
        self.favorite
    }

    pub fn sync_updated_at(&self) -> Option<&crate::sync::clock::Hlc> {
        self.updated_at.as_ref()
    }
}
