use chrono::{DateTime, Datelike, Local};
use serde::{Deserialize, Serialize};

use super::{current_unix_millis, store::create_item_id};
use crate::sync::{clock, record, Clock, Hlc, Tombstone};

pub const MAX_SNIPPETS: usize = 100;
pub const MAX_TITLE_CHARACTERS: usize = 40;
pub const MAX_TEXT_CHARACTERS: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardSnippet {
    pub id: String,
    pub title: String,
    pub text: String,
    #[serde(default, deserialize_with = "clock::lenient", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Hlc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
}

pub fn expand_snippet(text: &str, now: DateTime<Local>, clipboard: Option<&str>) -> String {
    const WEEKDAYS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
    text.replace("{{", "\u{0}")
        .replace("}}", "\u{1}")
        .replace("{datetime}", &now.format("%Y-%m-%d %H:%M").to_string())
        .replace("{date}", &now.format("%Y-%m-%d").to_string())
        .replace("{time}", &now.format("%H:%M").to_string())
        .replace("{weekday}", WEEKDAYS[now.weekday().num_days_from_monday() as usize])
        .replace("{clipboard}", clipboard.unwrap_or_default())
        .replace('\u{0}', "{")
        .replace('\u{1}', "}")
}

impl ClipboardSnippet {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn stamp(&mut self, stamp: Hlc) {
        self.device_id = Some(stamp.device.clone());
        self.updated_at = Some(stamp);
    }

    pub fn edit(&mut self, title: String, text: String, stamp: impl FnOnce() -> Hlc) {
        if self.title != title || self.text != text {
            self.title = title;
            self.text = text;
            self.stamp(stamp());
        }
    }
}

pub fn created_ms(id: &str) -> u64 {
    id.split('-').next().and_then(|prefix| prefix.parse().ok()).unwrap_or(0)
}

pub fn fill_missing(snippets: &mut [ClipboardSnippet], device: &str) {
    for snippet in snippets {
        let stamp = snippet.updated_at.get_or_insert_with(|| Hlc::from_millis(created_ms(&snippet.id), device));
        if snippet.device_id.is_none() {
            snippet.device_id = Some(stamp.device.clone());
        }
    }
}

pub fn all_stamps<'a>(snippets: &'a [ClipboardSnippet], tombstones: &'a [Tombstone]) -> impl Iterator<Item = &'a Hlc> {
    snippets.iter().filter_map(|snippet| snippet.updated_at.as_ref()).chain(tombstones.iter().map(|tombstone| &tombstone.deleted_at))
}

pub fn remove(snippets: &mut Vec<ClipboardSnippet>, tombstones: &mut Vec<Tombstone>, id: &str, clock: &mut Clock, wall: u64) -> bool {
    let before = snippets.len();
    snippets.retain(|snippet| snippet.id != id);
    if snippets.len() == before {
        return false;
    }
    record::bury(tombstones, id, clock.tick(wall));
    record::prune(tombstones, wall);
    true
}

pub fn adopt(snippets: &mut Vec<ClipboardSnippet>, tombstones: &mut Vec<Tombstone>, mut snippet: ClipboardSnippet, clock: &mut Clock, wall: u64) {
    if snippet.id.trim().is_empty() || snippets.iter().any(|kept| kept.id == snippet.id) {
        snippet.id = create_item_id(current_unix_millis(), &format!("snippet{}", snippets.len()));
    }
    record::unbury(tombstones, &snippet.id);
    snippet.stamp(clock.tick(wall));
    snippets.push(snippet);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn snippet(id: &str, text: &str) -> ClipboardSnippet {
        ClipboardSnippet { id: id.into(), title: text.into(), text: text.into(), updated_at: None, device_id: None }
    }

    #[test]
    fn old_snippets_get_their_creation_time_and_keep_reading() {
        let mut snippets: Vec<ClipboardSnippet> = serde_json::from_str(r#"[{"id":"1762300000000-snippet0","title":"a","text":"A"},{"id":"odd","title":"b","text":"B","updatedAt":"broken"}]"#).expect("old snippets");
        fill_missing(&mut snippets, "dev1");
        assert_eq!(snippets[0].updated_at, Some(Hlc::from_millis(1_762_300_000_000, "dev1")));
        assert_eq!(snippets[0].device_id.as_deref(), Some("dev1"));
        assert_eq!(snippets[1].updated_at, Some(Hlc::from_millis(0, "dev1")));
        let written = serde_json::to_string(&snippets[0]).expect("encode");
        assert!(written.contains(r#""updatedAt":"001762300000000-000000-dev1""#), "{written}");
        assert_eq!(serde_json::from_str::<ClipboardSnippet>(&written).expect("decode"), snippets[0]);
    }

    #[test]
    fn editing_stamps_only_a_real_change() {
        let mut clock = Clock::new("dev1");
        let mut snippets = vec![snippet("a", "A"), snippet("b", "B")];
        fill_missing(&mut snippets, "dev1");
        let untouched = snippets[1].clone();
        let before = snippets[0].updated_at.clone();
        snippets[0].edit("A".into(), "A".into(), || clock.tick(5_000));
        assert_eq!(snippets[0].updated_at, before);
        snippets[0].edit("A".into(), "changed".into(), || clock.tick(5_000));
        assert_eq!(snippets[0].updated_at, Some(Hlc::from_millis(5_000, "dev1")));
        assert_eq!(snippets[1], untouched);
    }

    #[test]
    fn deleting_leaves_a_tombstone_and_an_import_counts_as_a_local_change() {
        let mut clock = Clock::new("dev1");
        let (mut snippets, mut tombstones) = (vec![snippet("a", "A"), snippet("b", "B")], Vec::new());
        assert!(remove(&mut snippets, &mut tombstones, "a", &mut clock, 7_000));
        assert!(!remove(&mut snippets, &mut tombstones, "zzz", &mut clock, 7_000));
        assert_eq!(tombstones, vec![Tombstone::new("a", Hlc::from_millis(7_000, "dev1"))]);
        let mut imported = snippet("a", "again");
        imported.stamp(Hlc::from_millis(1, "other"));
        adopt(&mut snippets, &mut tombstones, imported, &mut clock, 8_000);
        adopt(&mut snippets, &mut tombstones, snippet("b", "clash"), &mut clock, 8_000);
        assert!(tombstones.is_empty());
        assert_eq!(snippets[1].updated_at, Some(Hlc::from_millis(8_000, "dev1")));
        assert_eq!(snippets[1].device_id.as_deref(), Some("dev1"));
        assert_ne!(snippets[2].id, "b");
    }

    #[test]
    fn variables_are_filled_in() {
        let now = Local.with_ymd_and_hms(2026, 11, 9, 14, 5, 0).single().expect("valid time");
        assert_eq!(
            expand_snippet("{date} {time} {weekday} [{clipboard}] {{date}}", now, Some("x")),
            "2026-11-09 14:05 周一 [x] {date}"
        );
        assert_eq!(expand_snippet("{datetime}", now, None), "2026-11-09 14:05");
        assert_eq!(expand_snippet("no vars", now, None), "no vars");
    }
}
