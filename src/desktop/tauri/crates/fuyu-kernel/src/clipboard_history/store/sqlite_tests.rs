use std::{
    fs,
    path::{Path, PathBuf},
};

use super::backup::{WINDOW_MS, WINDOW_OPENS};
use super::open::{open_history, Opened, Sink, DB_FILE};
use super::sqlite::{self, key};
use super::{load_history, HistoryStorage, PersistedClipboardHistory, HISTORY_VERSION};
use crate::clipboard_history::persist::write_history;
use crate::clipboard_history::{ClipboardHistoryItem, ClipboardHistorySettings};

const T0: i64 = 1_800_000_000_000;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dir(name: &str) -> Dir {
    let path = std::env::temp_dir().join(format!("fuyu-clip-sqlite-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("temp dir");
    Dir(path)
}

fn item(id: &str, copied_at: i64) -> ClipboardHistoryItem {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": "text",
        "hash": format!("hash-{id}"),
        "createdAt": copied_at,
        "copiedAt": copied_at,
        "favorite": false,
        "note": "",
        "preview": id,
        "text": format!("content-{id}"),
        "tags": []
    }))
    .expect("sample item")
}

fn history(ids: &[(&str, i64)]) -> PersistedClipboardHistory {
    let mut history = old_json(ids);
    history.settings.storage = HistoryStorage::Sqlite;
    history
}

fn old_json(ids: &[(&str, i64)]) -> PersistedClipboardHistory {
    PersistedClipboardHistory {
        version: HISTORY_VERSION,
        settings: ClipboardHistorySettings::default(),
        items: ids.iter().map(|(id, at)| item(id, *at)).collect(),
        snippets: Vec::new(),
        snippet_tombstones: Vec::new(),
        favorite_tombstones: Vec::new(),
        storage_notice: None,
    }
}

fn ids(history: &PersistedClipboardHistory) -> Vec<String> {
    history.items.iter().map(|item| item.id.clone()).collect()
}

fn json_ids(path: &Path) -> Vec<String> {
    ids(&load_history(path))
}

fn open(path: &Path, now: i64) -> Opened {
    open_history(path, now)
}

fn is_sqlite(sink: &Sink) -> bool {
    matches!(sink, Sink::Sqlite(_))
}

fn db_meta(dir: &Path, name: &str) -> Option<String> {
    let conn = sqlite::open_existing(&dir.join(DB_FILE)).expect("open db");
    sqlite::meta(&conn, name).expect("meta")
}

fn seeded(name: &str, ids: &[(&str, i64)]) -> (Dir, PathBuf) {
    let dir = dir(name);
    let json = dir.0.join("clipboard-history.json");
    write_history(&json, &history(ids)).expect("seed json");
    (dir, json)
}

#[test]
fn an_old_json_history_migrates_automatically_and_keeps_json_as_a_backup() {
    let legacy = r#"{"version":1,"settings":{"enabled":true,"captureImages":true,"maxItems":50},"items":[
        {"id":"a","kind":"text","hash":"hash-a","createdAt":5,"copiedAt":5,"favorite":true,"note":"n","preview":"a","text":"alpha"},
        {"id":"b","kind":"text","hash":"hash-b","createdAt":9,"copiedAt":9,"preview":"b","text":"beta"}]}"#;
    let dir = dir("legacy");
    let json = dir.0.join("clipboard-history.json");
    fs::write(&json, legacy).expect("legacy json");
    let opened = open(&json, T0);
    assert!(is_sqlite(&opened.sink));
    assert!(dir.0.join(DB_FILE).exists());
    assert_eq!(opened.history.settings.storage, HistoryStorage::Sqlite);
    assert_eq!(ids(&opened.history), ["a", "b"]);
    assert!(opened.history.items[0].favorite);
    assert_eq!(fs::read_to_string(&json).expect("backup kept"), legacy);
    drop(opened);
    assert!(!dir.0.join(format!("{DB_FILE}.tmp")).exists());
    assert_eq!(db_meta(&dir.0, key::SCHEMA).as_deref(), Some(sqlite::SCHEMA));
    assert!(db_meta(&dir.0, key::BACKUP_SHA).is_some());
    let reopened = open(&json, T0 + 1);
    assert!(is_sqlite(&reopened.sink));
    assert_eq!(ids(&reopened.history), ["a", "b"]);
    assert_eq!(reopened.history.items[0].note, "n");
}

#[test]
fn writes_land_in_the_database_and_read_back_in_order() {
    let (dir, json) = seeded("writes", &[("a", 30), ("b", 20)]);
    let mut opened = open(&json, T0);
    let mut next = history(&[("c", 40), ("a", 30), ("b", 20)]);
    next.items[1].note = "edited".into();
    opened.sink.write(&next).expect("write");
    drop(opened);
    let reopened = open(&json, T0 + 1);
    assert_eq!(ids(&reopened.history), ["c", "a", "b"]);
    assert_eq!(reopened.history.items[1].note, "edited");
    assert!(dir.0.join(DB_FILE).exists());
}

#[test]
fn a_delete_inside_the_window_also_leaves_the_backup_json() {
    let (dir, json) = seeded("shrink", &[("a", 30), ("b", 20), ("c", 10)]);
    let mut opened = open(&json, T0);
    let sha_before = db_meta(&dir.0, key::BACKUP_SHA);
    opened.sink.write(&history(&[("a", 30), ("c", 10)])).expect("delete b");
    assert_eq!(json_ids(&json), ["a", "c"]);
    opened.sink.write(&history(&[])).expect("clear");
    assert!(json_ids(&json).is_empty());
    drop(opened);
    let sha_after = db_meta(&dir.0, key::BACKUP_SHA);
    assert_ne!(sha_before, sha_after);
    let reopened = open(&json, T0 + 1);
    assert!(reopened.history.items.is_empty());
}

#[test]
fn a_broken_database_is_kept_aside_and_reported_instead_of_silently_remigrated() {
    let (dir, json) = seeded("broken", &[("a", 30), ("b", 20)]);
    fs::write(dir.0.join(DB_FILE), b"this is not a database").expect("garbage db");
    let opened = open(&json, T0);
    let notice = opened.history.storage_notice.clone().expect("notice");
    assert_eq!(notice.broken_file, format!("{DB_FILE}.broken-{T0}"));
    assert_eq!(notice.restored, 2);
    assert_eq!(fs::read(dir.0.join(&notice.broken_file)).expect("evidence kept"), b"this is not a database");
    assert!(is_sqlite(&opened.sink));
    assert_eq!(ids(&opened.history), ["a", "b"]);
    drop(opened);
    let again = open(&json, T0 + 1);
    assert_eq!(again.history.storage_notice, Some(notice));
}

#[test]
fn a_database_with_missing_meta_takes_the_same_path() {
    let (dir, json) = seeded("nometa", &[("a", 30)]);
    drop(sqlite::create(&dir.0.join(DB_FILE)).expect("bare db"));
    let opened = open(&json, T0);
    assert!(opened.history.storage_notice.is_some());
    assert!(dir.0.join(format!("{DB_FILE}.broken-{T0}")).exists());
    assert_eq!(ids(&opened.history), ["a"]);
}

#[test]
fn the_notice_goes_away_once_dismissed() {
    let (dir, json) = seeded("dismiss", &[("a", 30)]);
    fs::write(dir.0.join(DB_FILE), b"junk").expect("garbage db");
    let mut opened = open(&json, T0);
    let mut history = opened.history.clone();
    history.storage_notice = None;
    opened.sink.write(&history).expect("dismiss");
    drop(opened);
    assert!(open(&json, T0 + 1).history.storage_notice.is_none());
}

#[test]
fn what_the_old_version_deleted_stays_deleted_after_upgrading_again() {
    let (_dir, json) = seeded("roundtrip", &[("a", 30), ("b", 20)]);
    let mut opened = open(&json, T0);
    opened.sink.write(&history(&[("new", 50), ("a", 30), ("b", 20)])).expect("new item");
    drop(opened);
    write_history(&json, &old_json(&[("old", 40), ("b", 20)])).expect("old version rewrites json");
    let back = open(&json, T0 + 1);
    assert!(is_sqlite(&back.sink));
    assert_eq!(back.history.settings.storage, HistoryStorage::Sqlite);
    assert_eq!(ids(&back.history), ["new", "old", "b"]);
    drop(back);
    assert_eq!(ids(&open(&json, T0 + 2).history), ["new", "old", "b"]);
}

#[test]
fn the_backup_is_dropped_after_seven_days_and_three_launches() {
    let (dir, json) = seeded("window", &[("a", 30)]);
    drop(open(&json, T0));
    for launch in 1..WINDOW_OPENS {
        drop(open(&json, T0 + i64::from(launch)));
        assert!(json.exists(), "kept after launch {launch} inside seven days");
    }
    drop(open(&json, T0 + WINDOW_MS));
    assert!(!json.exists());
    assert!(db_meta(&dir.0, key::BACKUP_SHA).is_none());
    assert_eq!(ids(&open(&json, T0 + WINDOW_MS + 1).history), ["a"]);
}

#[test]
fn a_leftover_temp_database_is_discarded() {
    let (dir, json) = seeded("tmp", &[("a", 30)]);
    let tmp = dir.0.join(format!("{DB_FILE}.tmp"));
    fs::write(&tmp, b"half written").expect("tmp");
    let opened = open(&json, T0);
    assert!(!tmp.exists());
    assert_eq!(ids(&opened.history), ["a"]);
    assert!(opened.history.storage_notice.is_none());
}

#[test]
fn switching_back_to_json_writes_a_file_the_old_reader_understands() {
    let (dir, json) = seeded("rollback", &[("a", 30)]);
    let mut opened = open(&json, T0);
    let mut next = history(&[("b", 40), ("a", 30)]);
    next.settings.storage = HistoryStorage::Json;
    opened.sink.write(&next).expect("roll back");
    assert!(!is_sqlite(&opened.sink));
    assert!(!dir.0.join(DB_FILE).exists());
    assert_eq!(json_ids(&json), ["b", "a"]);
    drop(opened);
    let reopened = open(&json, T0 + 1);
    assert!(!is_sqlite(&reopened.sink));
    assert_eq!(ids(&reopened.history), ["b", "a"]);
}

#[test]
fn switching_to_the_database_again_migrates_on_the_next_write() {
    let (dir, json) = seeded("forward", &[("a", 30)]);
    let mut opened = open(&json, T0);
    let mut back = history(&[("a", 30)]);
    back.settings.storage = HistoryStorage::Json;
    opened.sink.write(&back).expect("roll back");
    back.settings.storage = HistoryStorage::Sqlite;
    opened.sink.write(&back).expect("forward");
    assert!(is_sqlite(&opened.sink));
    assert!(dir.0.join(DB_FILE).exists());
}

#[test]
fn a_fresh_install_starts_on_sqlite() {
    let dir = dir("fresh");
    let json = dir.0.join("clipboard-history.json");
    let mut opened = open(&json, T0);
    assert!(is_sqlite(&opened.sink));
    assert!(dir.0.join(DB_FILE).exists());
    assert!(!json.exists());
    assert_eq!(opened.history.settings.storage, HistoryStorage::Sqlite);
    opened.sink.write(&history(&[("a", 30)])).expect("write");
    assert!(!json.exists());
    drop(opened);
    let again = open(&json, T0 + 1);
    assert!(is_sqlite(&again.sink));
    assert_eq!(ids(&again.history), ["a"]);
}

#[test]
fn an_unreadable_backup_json_neither_wipes_the_database_nor_blocks_writes() {
    let (_dir, json) = seeded("unreadable", &[("a", 30), ("b", 20)]);
    drop(open(&json, T0));
    fs::write(&json, b"{ half written").expect("damage backup");
    let mut opened = open(&json, T0 + 1);
    assert_eq!(ids(&opened.history), ["a", "b"]);
    opened.sink.write(&history(&[("a", 30)])).expect("write despite the backup");
    drop(opened);
    assert_eq!(ids(&open(&json, T0 + 2).history), ["a"]);
}

fn synthetic(count: usize) -> PersistedClipboardHistory {
    let thumb = "data:image/png;base64,iVBORw0KGgo=";
    let mut history = old_json(&[]);
    history.items = (0..count)
        .map(|index| {
            let at = T0 - index as i64 * 60_000;
            let mut value = serde_json::json!({
                "id": format!("item-{index}"), "kind": "text", "hash": format!("hash-{index}"),
                "createdAt": at, "copiedAt": at, "favorite": index % 25 == 0,
                "note": if index % 40 == 0 { "备注 #tag" } else { "" }, "preview": format!("条目 {index}"),
                "text": format!("第 {index} 条：{}", "内容".repeat(index % 7 + 1)),
                "tags": if index % 40 == 0 { vec!["tag"] } else { Vec::new() },
            });
            if index % 25 == 7 {
                value["kind"] = "image".into();
                value["text"] = serde_json::Value::Null;
                value["image"] = serde_json::json!({ "width": 640, "height": 480, "byteSize": 4096, "originalPath": format!("/nowhere/{index}.png"), "thumbnailPath": format!("/nowhere/{index}-thumb.png"), "thumbnailDataUrl": thumb });
            }
            serde_json::from_value(value).expect("synthetic item")
        })
        .collect();
    history.snippets = (0..12).map(|index| serde_json::from_value(serde_json::json!({ "id": format!("snippet-{index}"), "title": format!("短语 {index}"), "text": format!("{{date}} 模板 {index}") })).expect("snippet")).collect();
    let stamp = |ms: u64| crate::sync::clock::Hlc::from_millis(ms, "devicea");
    history.snippet_tombstones = vec![crate::sync::Tombstone::new("snippet-gone", stamp(10))];
    history.favorite_tombstones = (0..5).map(|index| crate::sync::Tombstone::new(&format!("hash-unfavorited-{index}"), stamp(20 + index))).collect();
    history
}

fn as_value(history: &PersistedClipboardHistory) -> serde_json::Value {
    serde_json::to_value(history).expect("history json")
}

#[test]
fn a_synthetic_five_hundred_entry_history_survives_migration_trimming_and_the_way_back() {
    let dir = dir("synthetic");
    let json = dir.0.join("clipboard-history.json");
    let source = synthetic(500);
    assert_eq!(source.items.iter().filter(|item| item.image.is_some()).count(), 20);
    write_history(&json, &source).expect("old version writes json");
    let expected = load_history(&json);
    assert_eq!(expected.items.len(), 500);

    let mut opened = open(&json, T0);
    assert!(is_sqlite(&opened.sink) && dir.0.join(DB_FILE).exists());
    assert_eq!(as_value(&opened.history), as_value(&expected));
    drop(opened);
    let reopened = open(&json, T0 + 1);
    assert_eq!(as_value(&reopened.history), as_value(&expected));
    opened = reopened;

    let mut trimmed = opened.history.clone();
    trimmed.items.retain(|item| !item.id.ends_with('3'));
    trimmed.snippets.truncate(10);
    opened.sink.write(&trimmed).expect("delete fifty entries and two snippets");
    let backup = load_history(&json);
    assert_eq!(backup.items.len(), 450);
    assert_eq!(backup.snippets.len(), 10);
    assert_eq!(ids(&backup), ids(&trimmed));

    trimmed.settings.storage = HistoryStorage::Json;
    opened.sink.write(&trimmed).expect("switch back to json");
    drop(opened);
    assert!(!dir.0.join(DB_FILE).exists());
    let old_reader = load_history(&json);
    assert_eq!(old_reader.items.len(), 450);
    assert_eq!(old_reader.items.iter().filter(|item| item.favorite).count(), trimmed.items.iter().filter(|item| item.favorite).count());
    assert_eq!(old_reader.favorite_tombstones.len(), 5);
    assert_eq!(old_reader.snippet_tombstones.len(), 1);
    assert_eq!(serde_json::to_value(&old_reader.items).expect("items"), serde_json::to_value(&trimmed.items).expect("items"));
}

const FROZEN_V3: &str = r##"{"version":3,"settings":{"enabled":true,"captureImages":true,"maxItems":120,"shortcut":"Ctrl+Shift+W","retentionDays":30,"secrets":"mask","excludedApps":["keepass.exe"],"aiPrompts":[{"id":"p1","title":"Mail","prompt":"Make it formal"}]},"items":[
{"id":"1800000000300-aaaaaaaaaaaa","kind":"text","hash":"aaaaaaaaaaaa1111","createdAt":1800000000300,"copiedAt":1800000000300,"favorite":true,"note":"keep","preview":"hello","text":"hello world","pinKey":"K","pinOrder":0,"tags":["work"],"updatedAt":"0000018000000003-0000-devA","deviceId":"devA"},
{"id":"1800000000200-bbbbbbbbbbbb","kind":"image","hash":"bbbbbbbbbbbb2222","createdAt":1800000000200,"copiedAt":1800000000200,"favorite":false,"note":"","preview":"image","text":null,"image":{"width":10,"height":20,"byteSize":3,"originalPath":"clipboard-images/b.png","thumbnailPath":"clipboard-images/b-thumb.png","thumbnailDataUrl":null},"ocrText":"scanned"},
{"id":"1800000000100-cccccccccccc","kind":"files","hash":"cccccccccccc3333","createdAt":1800000000100,"copiedAt":1800000000100,"favorite":false,"note":"","preview":"2 files","text":null,"image":null,"files":["C:/a.txt","C:/b.txt"],"source":{"path":"C:/app.exe","name":"app"},"masked":false}
],"snippets":[{"id":"1800000000000-snippet0","title":"sig","text":"Regards"}],"snippetTombstones":[],"favoriteTombstones":[]}"##;

#[test]
fn a_frozen_v3_history_reads_survives_one_edit_and_every_other_field_stays() {
    let dir = dir("frozen");
    let json = dir.0.join("clipboard-history.json");
    fs::write(&json, FROZEN_V3).expect("frozen json");
    let before = as_value(&open(&json, T0).history);
    let mut opened = open(&json, T0 + 1);
    assert!(is_sqlite(&opened.sink));
    assert_eq!(ids(&opened.history), ["1800000000300-aaaaaaaaaaaa", "1800000000200-bbbbbbbbbbbb", "1800000000100-cccccccccccc"]);
    assert_eq!(opened.history.items[0].pin_key.as_deref(), Some("K"));
    assert_eq!(opened.history.items[1].ocr_text.as_deref(), Some("scanned"));
    assert_eq!(opened.history.items[2].files.as_ref().map(Vec::len), Some(2));
    assert_eq!(opened.history.snippets.len(), 1);
    assert_eq!(opened.history.settings.excluded_apps, ["keepass.exe"]);
    opened.history.items[1].note = "edited".into();
    let edited = opened.history.clone();
    opened.sink.write(&edited).expect("write");
    drop(opened);
    let after = as_value(&open(&json, T0 + 2).history);
    let mut expected = before.clone();
    expected["items"][1]["note"] = serde_json::json!("edited");
    assert_eq!(after, expected);
}

#[cfg(unix)]
#[test]
fn the_new_database_and_its_journal_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, json) = seeded("private", &[("a", 30)]);
    let mut opened = open(&json, T0);
    opened.sink.write(&history(&[("b", 40), ("a", 30)])).expect("write");
    for name in [DB_FILE.to_string(), format!("{DB_FILE}-wal")] {
        let path = dir.0.join(&name);
        if path.exists() {
            assert_eq!(fs::metadata(&path).expect("meta").permissions().mode() & 0o777, 0o600, "{name}");
        }
    }
    assert!(dir.0.join(DB_FILE).exists());
}

#[test]
fn removed_entries_leave_no_readable_text_in_the_database_file_after_a_checkpoint() {
    let (dir, json) = seeded("scrub", &[("gone", 30), ("kept", 20)]);
    let mut opened = open(&json, T0);
    assert!(is_sqlite(&opened.sink));
    opened.sink.write(&history(&[("kept", 20)])).expect("write");
    opened.sink.checkpoint().expect("checkpoint");
    let bytes = fs::read(dir.0.join(DB_FILE)).expect("db bytes");
    let found = |needle: &str| bytes.windows(needle.len()).any(|window| window == needle.as_bytes());
    assert!(found("content-kept"));
    assert!(!found("content-gone"));
}
