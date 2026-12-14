use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::HistoryWriter;
use crate::clipboard_history::{
    store::{open::open_history, PersistedClipboardHistory, HISTORY_VERSION},
    ClipboardHistoryItem, ClipboardHistorySettings,
};

const T0: i64 = 1_800_000_000_000;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dir(name: &str) -> Dir {
    let path = std::env::temp_dir().join(format!("fuyu-clip-reopen-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("temp dir");
    Dir(path)
}

fn history(ids: &[&str]) -> PersistedClipboardHistory {
    let items = ids
        .iter()
        .map(|id| {
            serde_json::from_value::<ClipboardHistoryItem>(serde_json::json!({
                "id": id, "kind": "text", "hash": format!("hash-{id}"), "createdAt": T0, "copiedAt": T0,
                "preview": id, "text": format!("content-{id}")
            }))
            .expect("item")
        })
        .collect();
    PersistedClipboardHistory { version: HISTORY_VERSION, settings: ClipboardHistorySettings::default(), items, ..PersistedClipboardHistory::default() }
}

fn ids_on_disk(json_path: &Path) -> Vec<String> {
    open_history(json_path, T0).history.items.into_iter().map(|item| item.id).collect()
}

fn opened_writer(json_path: &Path, debounce: Duration) -> HistoryWriter {
    let writer = HistoryWriter::new(json_path.to_path_buf(), debounce);
    writer.use_sink(open_history(json_path, T0).sink);
    writer
}

#[test]
fn a_flushed_change_is_there_when_the_history_is_opened_again() {
    let dir = dir("flushed");
    let path = dir.0.join("clipboard-history.json");
    let writer = opened_writer(&path, Duration::from_secs(30));
    writer.schedule(history(&["first"])).expect("schedule");
    writer.schedule(history(&["second", "first"])).expect("schedule again");
    writer.flush().expect("flush");
    assert_eq!(ids_on_disk(&path), ["second", "first"]);
    writer.shutdown();
    assert_eq!(ids_on_disk(&path), ["second", "first"]);
}

#[test]
fn an_unflushed_change_lands_once_the_debounce_runs_out() {
    let dir = dir("debounced");
    let path = dir.0.join("clipboard-history.json");
    let writer = opened_writer(&path, Duration::from_millis(100));
    writer.schedule(history(&["kept"])).expect("schedule");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen = ids_on_disk(&path);
    while seen.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        seen = ids_on_disk(&path);
    }
    assert_eq!(seen, ["kept"]);
    writer.shutdown();
}

#[test]
fn a_failed_write_is_reported_by_flush_and_the_next_write_recovers() {
    let dir = dir("failed");
    let folder = dir.0.join("not-yet");
    let path = folder.join("clipboard-history.json");
    let writer = HistoryWriter::new(path.clone(), Duration::from_secs(30));
    let mut secret = history(&["one"]);
    secret.items[0].text = Some("hunter2-super-secret".into());
    writer.schedule(secret).expect("schedule");
    let error = writer.flush().expect_err("the folder is missing");
    assert!(error.starts_with("Failed to write clipboard history"));
    assert!(!error.contains("hunter2"));
    fs::create_dir_all(&folder).expect("folder");
    writer.schedule(history(&["two"])).expect("schedule after the failure");
    writer.flush().expect("flush after the folder exists");
    let raw = fs::read_to_string(&path).expect("written");
    assert!(raw.contains("\"two\""));
    assert!(!raw.contains("hunter2"));
    writer.shutdown();
}
