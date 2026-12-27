use std::collections::BTreeMap;

use fuyu_contracts_clipboard::{Entry, Kind, Picture};
use fuyu_system_data::text::Spelling;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const HEAD_BYTES: usize = 16 * 1024;
pub const PREVIEW_CHARS: usize = 140;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
    pub original_path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub thumbnail_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub hash: String,
    pub created_at: i64,
    pub copied_at: i64,
    pub favorite: bool,
    pub note: String,
    pub preview: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<Image>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    pub tags: Vec<String>,
    pub masked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_order: Option<u32>,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<i64>,
    pub private: bool,
    pub from_sync: bool,
    pub long: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
    #[serde(skip)]
    pub missing: bool,
    #[serde(skip)]
    pub spelling: Option<Spelling>,
    #[serde(flatten)]
    pub other: BTreeMap<String, Value>,
}

pub fn head(text: &str, bytes: usize) -> &str {
    let mut end = bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub fn preview(text: &str) -> String {
    let mut out = String::new();
    let mut count = 0;
    for word in text.split_whitespace() {
        let gap = if out.is_empty() { None } else { Some(' ') };
        for letter in gap.into_iter().chain(word.chars()) {
            if count == PREVIEW_CHARS {
                out.push_str("...");
                return out;
            }
            out.push(letter);
            count += 1;
        }
    }
    out
}

pub fn file_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['/', '\\']);
    trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed)
}

pub fn program_name(path: &str) -> &str {
    let name = file_name(path);
    let at = name.len().saturating_sub(4);
    match name.get(at..) {
        Some(end) if at > 0 && [".app", ".exe"].iter().any(|one| end.eq_ignore_ascii_case(one)) => &name[..at],
        _ => name,
    }
}

pub fn files_preview(paths: &[String]) -> String {
    let first = paths.first().map(|path| file_name(path)).unwrap_or_default();
    match paths.len() {
        0 | 1 => first.to_owned(),
        more => format!("{first} +{}", more - 1),
    }
}

impl Item {
    pub fn park(&mut self) -> Option<(Option<String>, Option<String>)> {
        let too_long = self.text.as_ref().is_some_and(|text| text.len() > HEAD_BYTES);
        if !too_long && self.html.is_none() {
            return None;
        }
        let html = self.html.take();
        let full = self.text.take();
        self.text = full.as_deref().map(|text| head(text, HEAD_BYTES).to_owned());
        self.long = true;
        Some((full, html))
    }

    pub fn entry(&self) -> Entry {
        Entry::new()
            .with_id(self.id.clone())
            .with_kind(self.kind)
            .with_created_at(self.created_at)
            .with_copied_at(self.copied_at)
            .with_favorite(self.favorite)
            .with_masked(self.masked)
            .with_truncated(self.truncated)
            .with_preview(self.preview.clone())
            .with_note(if self.masked { String::new() } else { self.note.clone() })
            .with_tags(if self.masked { Vec::new() } else { self.tags.clone() })
            .with_source(self.source.as_ref().map(|source| source.name.clone()).filter(|name| !name.is_empty()))
            .with_picture(self.image.as_ref().filter(|_| self.kind == Kind::Image).map(|image| Picture::new().with_width(image.width).with_height(image.height).with_byte_size(image.byte_size)))
            .with_files(self.files.clone().unwrap_or_default())
    }
}
