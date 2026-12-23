use std::{fs, path::PathBuf, sync::Arc, time::Duration};

use serde_json::{json, Value};

use fuyu_kernel::{
    clipboard_history::{
        capture::ClipboardCapture,
        commands::{register, COMMAND_NAMES},
        edit::text_hash,
        history::{HistoryCore, HistoryHost, HISTORY_CHANGED_EVENT},
        link_store::LinkStore,
        links::CHANGED_EVENT as LINKS_CHANGED_EVENT,
        store::{preview_text, HISTORY_FILE_NAME, IMAGE_DIRECTORY_NAME},
    },
    commands::CommandTable,
    events::{RecordedEvents, Target},
    reminders::RecordedReminders,
    runtime::KernelEnv,
    settings::MemorySettings,
};

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct NobodyWatching;

impl HistoryHost for NobodyWatching {
    fn watching_changes(&self) -> bool {
        false
    }
}

fn open(home: &Home) -> Result<(CommandTable, Arc<HistoryCore>, RecordedEvents), String> {
    let events = RecordedEvents::default();
    let env = KernelEnv::headless(Arc::new(events.clone()), Arc::new(MemorySettings::new()), Arc::new(RecordedReminders::default()));
    let history = HistoryCore::new(
        env.clone(),
        Arc::new(NobodyWatching),
        home.0.join(HISTORY_FILE_NAME),
        home.0.join(IMAGE_DIRECTORY_NAME),
        Duration::from_secs(60),
    );
    let links = Arc::new(LinkStore::open(env, &home.0).map_err(|_| "the bookmarks could not be opened".to_owned())?);
    let downloads = home.0.clone();
    let mut table = CommandTable::new();
    register(&mut table, Arc::clone(&history), links, Arc::new(move || Some(downloads.clone())))?;
    Ok((table, history, events))
}

fn copy(history: &HistoryCore, text: &str) -> Result<String, String> {
    let capture = ClipboardCapture::Text { hash: text_hash(text), preview: preview_text(text), text: text.to_owned(), html: None };
    history.insert_capture(capture, None, false)?.map(|inserted| inserted.id).ok_or_else(|| "not stored".to_owned())
}

fn ids(snapshot: &Value) -> Vec<&str> {
    snapshot["items"].as_array().into_iter().flatten().filter_map(|item| item["id"].as_str()).collect()
}

#[test]
fn the_clipboard_history_works_through_the_command_table_and_survives_a_restart() {
    let home = Home(std::env::temp_dir().join(format!("fuyu-kernel-headless-clipboard-{}", std::process::id())));
    let _ = fs::remove_dir_all(&home.0);
    fs::create_dir_all(home.0.join(IMAGE_DIRECTORY_NAME)).expect("home");
    let (table, history, events) = open(&home).expect("open");
    assert!(COMMAND_NAMES.iter().all(|name| table.has(name)));
    let call = |name: &str, params: Value| table.call(name, params).unwrap_or_else(|error| panic!("{name}: {error}"));

    let first = copy(&history, "first").expect("first");
    let second = copy(&history, "second").expect("second");
    assert_eq!(ids(&call("get_clipboard_history", Value::Null)), [second.as_str(), first.as_str()]);
    events.take();

    let starred = call("toggle_clipboard_history_favorite", json!({ "id": first }));
    assert_eq!(starred["items"][1]["favorite"], true);
    assert_eq!(events.take(), [(Target::Everywhere, HISTORY_CHANGED_EVENT.to_owned(), Value::Null)]);
    assert_eq!(call("set_clipboard_history_item_note", json!({ "id": first, "note": "read #later" }))["items"][1]["tags"], json!(["later"]));
    assert_eq!(call("set_clipboard_pin_key", json!({ "id": first, "key": "k" }))["items"][1]["pinKey"], "K");
    assert_eq!(call("set_clipboard_pin_order", json!({ "ids": [first] }))["items"][1]["pinOrder"], 0);
    assert_eq!(call("edit_clipboard_history_text", json!({ "id": second, "text": "second, edited" }))["items"][0]["text"], "second, edited");
    assert_eq!(call("undo_clipboard_history_edit", json!({ "id": second }))["items"][0]["text"], "second");
    assert_eq!(ids(&call("delete_clipboard_history_item", json!({ "id": second }))), [first.as_str()]);
    assert_eq!(ids(&call("restore_clipboard_history_item", json!({ "id": second }))), [second.as_str(), first.as_str()]);
    assert!(ids(&call("delete_clipboard_history_items", json!({ "ids": [first, second] }))).is_empty());
    assert_eq!(ids(&call("restore_clipboard_history_items", json!({ "ids": [first, second] }))).len(), 2);
    let snippets = call("save_clipboard_snippet", json!({ "title": "Mail", "text": "Best regards" }));
    call("delete_clipboard_snippet", json!({ "id": snippets["snippets"][0]["id"] }));
    call("save_clipboard_snippet", json!({ "id": null, "title": "Kept", "text": "kept" }));
    call("dismiss_clipboard_storage_notice", json!({}));
    let exported = call("export_clipboard_history", json!({}));
    let content = fs::read_to_string(exported.as_str().expect("path")).expect("export");
    assert_eq!(call("import_clipboard_history", json!({ "content": content })), json!({ "items": 0, "snippets": 0 }));

    assert_eq!(table.call("toggle_clipboard_history_favorite", json!({ "id": "gone" })).expect_err("missing").message, "Clipboard history item was not found.");
    assert_eq!(table.call("import_clipboard_history", json!({ "content": "{}" })).expect_err("not an export").code, "clipboard.notExport");
    assert_eq!(table.call("set_clipboard_history_item_note", json!({ "id": first })).expect_err("no note").code, "bad-params");

    events.take();
    let link = call("add_clipboard_link", json!({ "url": "example.com" }));
    assert_eq!(events.take().into_iter().map(|(target, name, _)| (target, name)).collect::<Vec<_>>(), [(Target::Everywhere, LINKS_CHANGED_EVENT.to_owned())]);
    assert_eq!(call("import_clipboard_links", json!({ "content": "https://two.example" })), 1);
    call("move_clipboard_link", json!({ "id": link["links"][0]["id"], "to": 0 }));
    call("set_clipboard_link_settings", json!({ "settings": { "notice": false } }));
    assert!(call("export_clipboard_links", json!({})).as_str().is_some_and(|path| fs::metadata(path).is_ok()));
    let left = call("remove_clipboard_link", json!({ "id": link["links"][0]["id"] }));
    assert_eq!(call("get_clipboard_links", json!({})), left);

    assert_eq!(ids(&call("clear_clipboard_history", json!({}))), [first.as_str()]);
    history.shutdown();

    let (table, _, _) = open(&home).expect("reopen");
    let reopened = table.call("get_clipboard_history", json!({})).expect("reopened");
    assert_eq!(ids(&reopened), [first.as_str()]);
    let item = &reopened["items"][0];
    assert_eq!((&item["text"], &item["note"], &item["pinKey"], &item["favorite"]), (&json!("first"), &json!("read"), &json!("K"), &json!(true)));
    assert_eq!(reopened["snippets"][0]["title"], "Kept");
    assert_eq!(table.call("get_clipboard_links", json!({})).expect("links"), left);
}
