use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::{
    background::BackgroundSettings,
    events::{RecordedEvents, Target},
    locale::Locale,
    settings::{Settings, SettingsHub, SettingsReader, MAX_SETTINGS_FILE_BYTES, NOTICE_MUTES_KEY, SETTINGS_CHANGED_EVENT},
};

fn file(keys: Value) -> Settings {
    Settings::parse(&json!({ "app": "fuyu", "version": 1, "keys": keys }).to_string())
}

fn background(stored: Value) -> Value {
    serde_json::to_value(file(json!({ "fuyu-settings": stored.to_string() })).read::<BackgroundSettings>()).unwrap()
}

#[test]
fn the_defaults_are_the_ones_the_page_uses() {
    let shared: Value = serde_json::from_str(include_str!("background_defaults.json")).unwrap();
    let Value::Object(mut defaults) = serde_json::to_value(BackgroundSettings::default()).unwrap() else { panic!("an object") };
    assert_eq!(defaults.remove("gameDoNotDisturb"), Some(json!(cfg!(not(target_os = "macos")))));
    assert_eq!(defaults.keys().collect::<Vec<_>>(), shared.as_object().unwrap().keys().collect::<Vec<_>>());
    assert_eq!(background(shared), serde_json::to_value(BackgroundSettings::default()).unwrap());
}

#[test]
fn a_bad_or_missing_field_falls_back_alone() {
    let read = background(json!({
        "agentAlertSeconds": 15,
        "agentAlertStarted": "sometimes",
        "agentKeepAwake": "yes",
        "agentKeepAwakeScope": "sometimes",
        "agentKeepAwakeOnBattery": 1,
        "agentCostBudgetDaily": 12.5,
        "gameModeApps": [{ "process": "game.exe", "name": "Game", "action": "quiet" }],
        "calendarRemindMinutes": -5,
        "panelWidth": 900,
    }));
    assert_eq!(read["agentAlertSeconds"], 15);
    assert_eq!(read["agentAlertStarted"], "off");
    assert_eq!(read["agentKeepAwake"], true);
    assert_eq!(read["agentKeepAwakeScope"], "mobileConnected");
    assert_eq!(read["agentKeepAwakeOnBattery"], false);
    assert_eq!(read["agentCostBudgetDaily"], 12.5);
    assert_eq!(read["gameModeApps"][0]["process"], "game.exe");
    assert_eq!(read["calendarRemindMinutes"], 10);
    assert_eq!(read["messageNotice"], "banner");
    assert!(read.get("panelWidth").is_none());
}

#[test]
fn a_damaged_file_reads_as_the_defaults() {
    let defaults = BackgroundSettings::default();
    for text in ["", "not json", "[]", r#"{"app":"fuyu","version":1}"#, r#"{"keys":{"fuyu-settings":3}}"#, r#"{"keys":{"fuyu-settings":"{"}}"#, r#"{"keys":{"fuyu-settings":"[]"}}"#] {
        assert_eq!(Settings::parse(text).read::<BackgroundSettings>(), defaults, "{text}");
    }
    let huge = format!(r#"{{"keys":{{"fuyu-locale":"en","fuyu-x":"{}"}}}}"#, "a".repeat(MAX_SETTINGS_FILE_BYTES));
    assert_eq!(Settings::parse(&huge), Settings::default());
}

#[test]
fn saving_settings_tells_the_host_only_which_background_keys_changed() {
    let events = Arc::new(RecordedEvents::default());
    let kernel = SettingsHub::new(events.clone(), file(json!({ "fuyu-locale": "en", "fuyu-settings": "{}" })));
    assert!(kernel.replace_settings(file(json!({ "fuyu-locale": "en", "fuyu-settings": "{}", "fuyu-page-icons": "{}" }))).is_none());

    let change = kernel.replace_settings(file(json!({ "fuyu-locale": "en", "fuyu-settings": r#"{"agentAlertSeconds":3}"# }))).unwrap();
    kernel.announce(&change);
    assert_eq!(events.take(), [(Target::PluginHost, SETTINGS_CHANGED_EVENT.to_owned(), json!({ "keys": ["fuyu-settings"] }))]);
    assert_eq!(serde_json::to_value(kernel.settings().read::<BackgroundSettings>()).unwrap()["agentAlertSeconds"], 3);
    let reader: &dyn SettingsReader = &kernel;
    assert_eq!(serde_json::to_value(reader.read::<BackgroundSettings>()).unwrap()["agentAlertSeconds"], 3);
}

#[test]
fn the_language_comes_from_the_file_until_the_page_or_a_sync_changes_it() {
    let kernel = SettingsHub::new(Arc::new(RecordedEvents::default()), file(json!({ "fuyu-locale": "en" })));
    assert_eq!(kernel.locale(), Locale::English);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    kernel.on_locale(move |locale| log.lock().unwrap().push(locale));

    kernel.set_locale(Locale::English);
    kernel.set_locale(Locale::Chinese);
    let saved = kernel.replace_settings(file(json!({ "fuyu-locale": "zh-CN" }))).unwrap();
    kernel.announce(&saved);
    assert_eq!(*seen.lock().unwrap(), [Locale::Chinese]);

    let synced = kernel.replace_settings(file(json!({ "fuyu-locale": "en" }))).unwrap();
    kernel.announce(&synced);
    assert_eq!(*seen.lock().unwrap(), [Locale::Chinese, Locale::English]);

    let cleared = kernel.replace_settings(file(json!({}))).unwrap();
    kernel.announce(&cleared);
    assert_eq!(kernel.locale(), Locale::English);
    assert_eq!(SettingsHub::new(Arc::new(RecordedEvents::default()), Settings::default()).locale(), Locale::Chinese);
}

#[test]
fn games_on_the_list_and_full_screen_with_do_not_disturb_are_quiet() {
    let settings = |dnd: bool| -> BackgroundSettings {
        let stored = json!({
            "gameDoNotDisturb": dnd,
            "gameModeApps": [
                { "process": "Game.exe", "name": "Game", "action": "quiet" },
                { "process": "player", "name": "Player", "action": "tuck" },
            ],
        });
        file(json!({ "fuyu-settings": stored.to_string() })).read()
    };
    assert!(settings(true).quiets(true, None, false));
    assert!(!settings(false).quiets(true, None, false));
    assert!(!settings(true).quiets(false, None, false));
    assert!(settings(false).quiets(false, Some("game"), false));
    assert!(settings(false).quiets(false, Some(" GAME.EXE "), false));
    assert!(!settings(false).quiets(false, Some("player.exe"), false));
    assert!(!settings(false).quiets(false, Some(""), false));
}

#[test]
fn an_app_that_waits_until_it_fills_the_screen_is_quiet_only_then() {
    let read = |action: &str| -> BackgroundSettings {
        let app = json!([{ "process": "slides.exe", "name": "Slides", "action": action, "onlyWhenFilled": true }]);
        file(json!({ "fuyu-settings": json!({ "gameDoNotDisturb": false, "gameModeApps": app }).to_string() })).read()
    };
    let slides = Some("slides.exe");
    assert!(!read("both").quiets(false, slides, false));
    assert!(read("both").quiets(false, slides, true));
    assert!(read("both").tells_filled_windows_apart());
    assert!(!read("tuck").quiets(false, slides, true));
    assert!(read("tuck").tells_filled_windows_apart());
    assert!(read("quiet").quiets(false, slides, false), "a row without that choice keeps working as before");
    assert!(!read("quiet").tells_filled_windows_apart());

    let always: BackgroundSettings = file(json!({
        "fuyu-settings": json!({ "gameModeApps": [{ "process": "slides.exe", "name": "Slides", "action": "tuck" }] }).to_string()
    }))
    .read();
    assert!(always.tells_filled_windows_apart());
}

#[test]
fn a_whole_path_saved_on_a_list_matches_the_program_file() {
    for written in ["C:\\Apps\\Player.exe", " \"C:\\My Apps\\Player.exe\" ", "D:/Apps/Player.exe", "\"C:\\Player.exe\" \"D:\\a.mkv\""] {
        let app = json!([{ "process": written, "name": written, "action": "quiet" }]);
        let stored = json!({ "gameDoNotDisturb": false, "gameModeApps": app, "notFullscreenApps": app });
        let read: BackgroundSettings = file(json!({ "fuyu-settings": stored.to_string() })).read();
        assert_eq!(read.not_fullscreen_keys(), ["player"], "{written}");
        assert!(read.quiets(false, Some("player.exe"), false), "{written}");
        assert!(!read.quiets(false, Some("apps"), false), "{written}");
    }
}

#[test]
fn programs_listed_as_not_full_screen_are_read_and_leave_the_list_of_games_in_charge() {
    let read = |listed: Value| -> BackgroundSettings {
        let stored = json!({
            "gameDoNotDisturb": false,
            "gameModeApps": [{ "process": "Game.exe", "name": "Game", "action": "quiet" }],
            "notFullscreenApps": listed,
        });
        file(json!({ "fuyu-settings": stored.to_string() })).read()
    };
    let both = read(json!([{ "process": " Game.EXE ", "name": "Game" }, { "process": "player", "name": "Player" }, { "process": " ", "name": "" }]));
    assert_eq!(both.not_fullscreen_keys(), ["game", "player"]);
    assert!(both.quiets(false, Some("game.exe"), false));
    assert!(!both.quiets(false, Some("player.exe"), false));

    for damaged in [Value::Null, json!("player.exe"), json!([{ "name": "Player" }])] {
        let read = read(damaged);
        assert!(read.not_fullscreen_keys().is_empty());
        assert!(read.quiets(false, Some("game.exe"), false));
    }
}

#[test]
fn muted_plugins_are_read_from_the_settings_file() {
    let muted = |raw: &str| file(json!({ "fuyu-plugin-notice-mutes": raw })).list(NOTICE_MUTES_KEY);
    assert_eq!(muted(r#"["one"," two ",3,""]"#), ["one", "two"]);
    assert!(muted("not json").is_empty());
    assert!(file(json!({})).list(NOTICE_MUTES_KEY).is_empty());
}
