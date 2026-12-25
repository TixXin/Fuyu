use serde::{Deserialize, Serialize};

pub const FOLDER: &str = "history";
pub const MOST: usize = 100;
pub const MAX_TEXT: usize = 1_000;
const DAY_MS: u64 = 86_400_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub at_ms: u64,
    pub width: u32,
    pub height: u32,
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

impl Entry {
    pub fn file(&self) -> String {
        format!("{FOLDER}/{}", self.name)
    }
}

pub fn full_path(data_dir: &str, path: &str) -> String {
    let path = path.replace('\\', "/");
    if data_dir.is_empty() || path.starts_with('/') || path.as_bytes().get(1..3) == Some(b":/") {
        return path;
    }
    format!("{}/{path}", data_dir.replace('\\', "/").trim_end_matches('/'))
}

pub fn numbered_name(entries: &[Entry], stem: &str) -> String {
    let mut copy = 1;
    loop {
        let name = crate::save::numbered(stem, copy, "png");
        if entries.iter().all(|entry| !entry.name.eq_ignore_ascii_case(&name)) {
            return name;
        }
        copy += 1;
    }
}

pub fn expired(entries: &mut Vec<Entry>, days: u32, now_ms: u64) -> Vec<Entry> {
    let oldest = (days > 0).then(|| now_ms.saturating_sub(u64::from(days) * DAY_MS));
    let mut kept = 0;
    let (stay, gone): (Vec<Entry>, Vec<Entry>) = std::mem::take(entries).into_iter().partition(|entry| {
        if entry.kept {
            return true;
        }
        let stays = kept < MOST && oldest.is_none_or(|oldest| entry.at_ms >= oldest);
        kept += usize::from(stays);
        stays
    });
    *entries = stay;
    gone
}

fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(u32::from(c) - 0xfee0).unwrap_or(c),
            _ => c,
        })
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn found<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let query = plain(query);
    entries
        .iter()
        .filter(|entry| query.is_empty() || plain(entry.text.as_deref().unwrap_or_default()).contains(&query) || plain(&entry.name).contains(&query))
        .collect()
}
