use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Runner};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::{PageKeys, bring, page_keys};
use crate::old::Install;
use crate::tests::sqlite_store;
use crate::weblocal::storage::OLD_ORIGIN;

struct NeverUp;

impl Runner for NeverUp {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(std::future::pending())
    }
}

struct Computer {
    root: TempDir,
}

impl Computer {
    fn new() -> Self {
        Self { root: tempfile::tempdir().unwrap() }
    }

    fn at(&self, relative: &str) -> PathBuf {
        relative.split('/').fold(self.root.path().to_path_buf(), |path, part| path.join(part))
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.at(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn install(&self) -> Install {
        Install {
            asked: None,
            profile: Some(self.at("me")),
            app_data: Some(self.at("roaming")),
            web_data: Some(self.at("webview")),
            program: Some(self.at("program")),
            knows_portable: true,
            version: "0.5.0".into(),
        }
    }

    fn web(&self, translation: &Value, screenshot: &Value) {
        fs::create_dir_all(self.at("webview/Default")).unwrap();
        let (translation, screenshot) = (translation.to_string(), screenshot.to_string());
        let pairs = [("fuyu-translation-settings", &*translation), ("fuyu-screenshot-settings", &*screenshot)];
        sqlite_store(&self.at("webview/Default/LocalStorage"), OLD_ORIGIN, &pairs);
    }

    fn database(&self, settings: &str) {
        fs::create_dir_all(self.at("me/.fuyu")).unwrap();
        let db = rusqlite::Connection::open(self.at("me/.fuyu/clipboard-history.db")).unwrap();
        db.execute_batch("create table meta(key text, value text)").unwrap();
        db.execute("insert into meta values('settings', ?1)", [settings]).unwrap();
    }

    fn kernel(&self) -> Kernel {
        Kernel::new(Options {
            home: self.at("new/kernel"),
            runner: Arc::new(NeverUp),
            tells: Arc::new(|_| {}),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: BTreeSet::new(),
            limits: Limits::default(),
            runtime: tokio::runtime::Handle::current(),
        })
    }

    fn keys(&self) -> Value {
        let text = fs::read_to_string(self.at("new/kernel/keys.json")).unwrap_or_else(|_| "{}".into());
        serde_json::from_str::<Value>(&text).unwrap()["keys"].clone()
    }

    fn old_files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        let mut folders = vec![self.at("me"), self.at("webview")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                match path.is_dir() {
                    true => folders.push(path),
                    false => found.push((path.clone(), fs::read(path).unwrap())),
                }
            }
        }
        found.sort();
        found
    }
}

fn plugin_list(entries: &[(&str, &str, &str)]) -> String {
    entries.iter().map(|(id, key, value)| format!("- id: {id}\n  config:\n    {key}: \"{value}\"\n")).collect()
}

fn everything_changed(computer: &Computer) {
    let translation = json!({ "shortcut": "Ctrl+Alt+Y", "selectionShortcut": "Alt+Q" });
    let shortcuts = json!({
        "region": "Ctrl+Alt+1", "copy": "Ctrl+Alt+2", "text": "Ctrl+Alt+3", "translate": "Ctrl+Alt+4",
        "fullscreen": "Ctrl+Alt+7", "last": "Ctrl+Alt+8", "delayed": "Ctrl+Alt+9", "pins": "Ctrl+Alt+P",
        "long": "Ctrl+Alt+5", "record": "Ctrl+Alt+6"
    });
    computer.web(&translation, &json!({ "shortcuts": shortcuts, "version": 2 }));
    computer.database(&json!({ "shortcut": "Ctrl+Alt+V", "shortcutEnabled": true }).to_string());
    let list = plugin_list(&[
        ("timer", "shortcut", "Ctrl+Alt+M"),
        ("todos", "quickAddShortcut", "Alt+Shift+T"),
        ("calendar", "joinShortcut", "Alt+Shift+J"),
    ]);
    computer.write("me/.fuyu/plugins-v3/plugins.yml", &list);
    let overrides = json!({
        "search": { "open": "Alt+Space" },
        "@fuyu/file-search": { "open": "Ctrl+Alt+G" },
        "github-issues": { "refresh": "Ctrl+Alt+H" },
        "text-actions": { "open": "Ctrl+Alt+W" },
        "@fuyu/selection-ask": { "ask": "Ctrl+Alt+X" }
    });
    computer.write("me/.fuyu/plugins-v3/keybindings.json", &overrides.to_string());
}

#[tokio::test]
async fn every_changed_shortcut_reaches_its_plugin_once_and_old_files_stay() {
    let computer = Computer::new();
    everything_changed(&computer);
    let before = computer.old_files();
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(20));
    let expected = json!({
        "@fuyu/translation": { "open": "Ctrl+Alt+Y", "selection": "Alt+Q", "region": "Ctrl+Alt+4" },
        "@fuyu/screenshot": {
            "region": "Ctrl+Alt+1", "copy": "Ctrl+Alt+2", "text": "Ctrl+Alt+3", "long": "Ctrl+Alt+5",
            "fullscreen": "Ctrl+Alt+7", "last": "Ctrl+Alt+8", "delayed": "Ctrl+Alt+9"
        },
        "@fuyu/pins": { "toggle": "Ctrl+Alt+P" },
        "@fuyu/clipboard-history": { "open": "Ctrl+Alt+V" },
        "@fuyu/timer": { "open": "Ctrl+Alt+M" },
        "@fuyu/todos": { "add": "Alt+Shift+T" },
        "@fuyu/calendar": { "join": "Alt+Shift+J" },
        "@fuyu/search": { "open": "Alt+Space" },
        "@fuyu/file-search": { "open": "Ctrl+Alt+G" },
        "@fuyu/github-issues": { "refresh": "Ctrl+Alt+H" },
        "@fuyu/text-actions": { "open": "Ctrl+Alt+W", "explain": "Ctrl+Alt+X" }
    });
    assert_eq!(computer.keys(), expected);
    assert_eq!(computer.old_files(), before);

    kernel.set_key("@fuyu/timer", "open", None).unwrap();
    assert_eq!(bring(&computer.kernel(), &computer.install()), Ok(0));
    assert!(computer.keys().get("@fuyu/timer").is_none());
}

#[tokio::test]
async fn the_usual_keys_and_the_older_usual_keys_stay_behind() {
    let computer = Computer::new();
    let translation = json!({ "shortcut": "Alt+C", "selectionShortcut": "alt + ctrl + t" });
    let shortcuts = json!({ "region": "Ctrl+Shift+1", "last": "", "pins": "" });
    computer.web(&translation, &json!({ "shortcuts": shortcuts }));
    computer.database(&json!({ "shortcut": "Ctrl+X", "shortcutEnabled": true }).to_string());
    computer.write("me/.fuyu/plugins-v3/plugins.yml", &plugin_list(&[("timer", "shortcut", "Ctrl+Alt+K"), ("todos", "quickAddShortcut", "")]));
    computer.write("me/.fuyu/plugins-v3/keybindings.json", r#"{"@fuyu/file-search":{"open":"Ctrl+Alt+F"}}"#);
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(0));
    assert_eq!(computer.keys(), json!({}));
    assert!(kernel.key_brought("@fuyu/timer", "open"));
}

#[tokio::test]
async fn a_shortcut_switched_off_stays_off_and_a_choice_already_made_stays() {
    let computer = Computer::new();
    computer.web(&json!({ "shortcut": "", "selectionShortcut": "Alt+Q" }), &json!({ "shortcuts": { "region": "" } }));
    computer.database(&json!({ "shortcut": "Ctrl+Shift+W", "shortcutEnabled": false }).to_string());
    computer.write("me/.fuyu/plugins-v3/plugins.yml", &plugin_list(&[("timer", "shortcut", "")]));
    let kernel = computer.kernel();
    kernel.set_key("@fuyu/translation", "selection", Some("Ctrl+Alt+S")).unwrap();
    assert_eq!(bring(&kernel, &computer.install()), Ok(4));
    let expected = json!({
        "@fuyu/translation": { "open": "", "selection": "Ctrl+Alt+S" },
        "@fuyu/screenshot": { "region": "" },
        "@fuyu/clipboard-history": { "open": "" },
        "@fuyu/timer": { "open": "" }
    });
    assert_eq!(computer.keys(), expected);
}

#[tokio::test]
async fn what_cannot_be_read_now_is_tried_again() {
    let computer = Computer::new();
    computer.database(&json!({ "shortcut": "Ctrl+Alt+V" }).to_string());
    let list = computer.at("me/.fuyu/plugins-v3/plugins.yml");
    fs::create_dir_all(&list).unwrap();
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(1));
    assert!(!kernel.key_brought("@fuyu/timer", "open"));
    assert_eq!(computer.keys()["@fuyu/clipboard-history"]["open"], "Ctrl+Alt+V");

    fs::remove_dir(&list).unwrap();
    computer.write("me/.fuyu/plugins-v3/plugins.yml", &plugin_list(&[("timer", "shortcut", "Ctrl+Alt+M")]));
    assert_eq!(bring(&kernel, &computer.install()), Ok(1));
}

#[tokio::test]
async fn damaged_files_move_nothing_from_themselves_and_the_rest_comes_over() {
    let computer = Computer::new();
    computer.write("me/.fuyu/plugins-v3/keybindings.json", "{ half");
    computer.write("me/.fuyu/clipboard-history.db", "not a database");
    computer.write("me/.fuyu/plugins-v3/plugins.yml", &plugin_list(&[("timer", "shortcut", "Ctrl+Alt+M")]));
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(1));
    assert!(kernel.key_brought("@fuyu/timer", "open"));
    assert!(!kernel.key_brought("@fuyu/clipboard-history", "open"));

    assert!(!kernel.key_brought("@fuyu/search", "open"));
    computer.write("me/.fuyu/plugins-v3/keybindings.json", r#"{"search":{"open":"Alt+Space"}}"#);
    assert_eq!(bring(&kernel, &computer.install()), Ok(1));
    assert_eq!(computer.keys()["@fuyu/search"]["open"], "Alt+Space");
    fs::remove_file(computer.at("me/.fuyu/clipboard-history.db")).unwrap();
    computer.database(&json!({ "shortcut": "Ctrl+Alt+V" }).to_string());
    assert_eq!(bring(&kernel, &computer.install()), Ok(1));
    assert_eq!(computer.keys()["@fuyu/clipboard-history"]["open"], "Ctrl+Alt+V");
}

#[tokio::test]
async fn an_older_clipboard_file_of_another_shape_does_not_stop_the_other_shortcuts() {
    for odd in ["[]", "7", "\"text\"", "{}", "{ half"] {
        let computer = Computer::new();
        computer.write("me/.fuyu/clipboard-history.json", odd);
        computer.write("me/.fuyu/plugins-v3/plugins.yml", &plugin_list(&[("timer", "shortcut", "Ctrl+Alt+M")]));
        assert_eq!(bring(&computer.kernel(), &computer.install()), Ok(1), "{odd}");
    }
    let computer = Computer::new();
    computer.write("me/.fuyu/clipboard-history.json", r#"{"settings":{"shortcut":"Ctrl+Alt+V"}}"#);
    assert_eq!(bring(&computer.kernel(), &computer.install()), Ok(1));
    assert_eq!(computer.keys()["@fuyu/clipboard-history"]["open"], "Ctrl+Alt+V");
}

#[tokio::test]
async fn a_database_that_never_held_clipboard_settings_is_not_asked_again() {
    let computer = Computer::new();
    computer.database("{}");
    let db = rusqlite::Connection::open(computer.at("me/.fuyu/clipboard-history.db")).unwrap();
    db.execute("delete from meta", []).unwrap();
    drop(db);
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(0));
    assert!(kernel.key_brought("@fuyu/clipboard-history", "open"));
}

#[tokio::test]
async fn settings_of_the_clipboard_before_it_had_a_database_come_over() {
    let computer = Computer::new();
    computer.write("me/.fuyu/clipboard-history.json", r#"{"settings":{"shortcut":"Ctrl+Alt+B"},"entries":[]}"#);
    assert_eq!(bring(&computer.kernel(), &computer.install()), Ok(1));
    assert_eq!(computer.keys(), json!({ "@fuyu/clipboard-history": { "open": "Ctrl+Alt+B" } }));
}

#[tokio::test]
async fn a_computer_without_the_old_version_marks_nothing() {
    let computer = Computer::new();
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(0));
    assert!(!kernel.key_brought("@fuyu/timer", "open"));
    assert!(!Path::new(&computer.at("new/kernel/keys.json")).exists());
}

#[tokio::test]
async fn a_row_added_later_still_comes_over_to_someone_already_moved() {
    let computer = Computer::new();
    computer.database(&json!({ "shortcut": "Ctrl+Alt+V" }).to_string());
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(1));
    let file = computer.at("new/kernel/keys.json");
    let mut set: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    set["moved"].as_array_mut().unwrap().retain(|mark| mark != "@fuyu/timer open");
    fs::write(&file, set.to_string()).unwrap();
    computer.write("me/.fuyu/plugins-v3/plugins.yml", &plugin_list(&[("timer", "shortcut", "Ctrl+Alt+M")]));
    assert_eq!(bring(&computer.kernel(), &computer.install()), Ok(1));
    assert_eq!(computer.keys()["@fuyu/timer"]["open"], "Ctrl+Alt+M");
}

#[test]
fn changed_page_keys_are_read_and_usual_ones_are_not() {
    let computer = Computer::new();
    assert_eq!(page_keys(&computer.install()).unwrap(), None);
    computer.write("me/.fuyu/todos.json", "{}");
    fs::create_dir_all(computer.at("webview/Default")).unwrap();
    let settings = json!({ "pageNextShortcut": "Ctrl+PageDown", "pagePreviousShortcut": "ctrl+shift+tab", "pageDigitModifiers": "Ctrl" });
    sqlite_store(&computer.at("webview/Default/LocalStorage"), OLD_ORIGIN, &[("fuyu-settings", &settings.to_string())]);
    let found = page_keys(&computer.install()).unwrap().unwrap();
    assert_eq!(found, PageKeys { next: Some("Ctrl+PageDown".into()), previous: None, digits: Some("Ctrl".into()) });
}

#[tokio::test]
async fn the_island_keys_come_over_and_the_layer_key_only_when_it_was_picked() {
    for (picked, layer) in [(false, Value::Null), (true, json!("Ctrl+Alt+L"))] {
        let computer = Computer::new();
        computer.write("me/.fuyu/todos.json", "{}");
        fs::create_dir_all(computer.at("webview/Default")).unwrap();
        let settings = json!({ "islandExpandShortcut": "Ctrl+Alt+E", "islandLayerShortcut": "Ctrl+Alt+L", "islandLayerShortcutChosen": picked });
        sqlite_store(&computer.at("webview/Default/LocalStorage"), OLD_ORIGIN, &[("fuyu-settings", &settings.to_string())]);
        bring(&computer.kernel(), &computer.install()).unwrap();
        assert_eq!(computer.keys()["fuyu"]["open-island"], "Ctrl+Alt+E");
        assert_eq!(computer.keys()["fuyu"]["island-layer"], layer);
    }
}

#[tokio::test]
async fn escaped_quotes_in_plugins_yml_do_not_block_shortcut_migration() {
    let computer = Computer::new();
    let list = "- id: app-notices\n  config:\n    apps: \"[{\\\"id\\\":\\\"a\\\",\\\"name\\\":\\\"App\\\"}]\"\n- id: timer\n  config:\n    shortcut: \"Ctrl+Alt+M\"\n";
    computer.write("me/.fuyu/plugins-v3/plugins.yml", list);
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(1));
    assert_eq!(computer.keys()["@fuyu/timer"]["open"], "Ctrl+Alt+M");
}

#[tokio::test]
async fn window_snap_overrides_come_over_and_defaults_stay_behind() {
    let computer = Computer::new();
    let overrides = json!({
        "@fuyu/window-snap": {
            "left-half": "Alt+Shift+Left",
            "right-half": "Ctrl+Alt+Right",
            "maximize": "",
            "next-display": "Alt+Shift+Right"
        }
    });
    computer.write("me/.fuyu/plugins-v3/keybindings.json", &overrides.to_string());
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(3));
    assert_eq!(
        computer.keys()["@fuyu/window-snap"],
        json!({
            "left-half": "Alt+Shift+Left",
            "maximize": "",
            "next-display": "Alt+Shift+Right"
        })
    );
}

#[tokio::test]
async fn non_leading_id_and_comments_or_blank_lines_in_config_still_bring_shortcuts() {
    let computer = Computer::new();
    let list = "\
- disabled: false
  id: timer
  config:
    # comment inside config

    shortcut: \"Ctrl+Alt+M\"
- config:
    # another comment
    quickAddShortcut: \"Alt+Shift+T\"
  id: todos
- id: calendar
  config:

    joinShortcut: \"Alt+Shift+J\"
";
    computer.write("me/.fuyu/plugins-v3/plugins.yml", list);
    let kernel = computer.kernel();
    assert_eq!(bring(&kernel, &computer.install()), Ok(3));
    assert_eq!(computer.keys()["@fuyu/timer"]["open"], "Ctrl+Alt+M");
    assert_eq!(computer.keys()["@fuyu/todos"]["add"], "Alt+Shift+T");
    assert_eq!(computer.keys()["@fuyu/calendar"]["join"], "Alt+Shift+J");
}
