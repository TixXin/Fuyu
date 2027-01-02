use std::fs;

use super::*;

const OLD: &str = "- id: timer\n  disabled: true\n  config:\n    sound: false\n    disabled: false\n- disabled: false\n  id: claude-usage\n- id: ask\n  disabled: true # mine\n- id: \"@fuyu/stock\"\n  name: ./stock.mjs\n  source: market\n- id: '@fuyu/bookmarks'\n  disabled: True\n";

fn old(text: &str) -> Switches {
    parsed(text).unwrap()
}

#[test]
fn an_old_switch_decides_the_plugin_that_took_its_place() {
    let old = old(OLD);
    assert_eq!(old.wanted("@fuyu/agent-usage"), Some(true));
    assert_eq!(old.wanted("@fuyu/ask"), Some(false));
    assert_eq!(old.wanted("@fuyu/timer"), Some(false));
    assert_eq!(old.wanted("@fuyu/stock"), Some(true));
    assert_eq!(old.wanted("@fuyu/bookmarks"), Some(false));
    assert_eq!(old.wanted("@fuyu/about"), None);
}

#[test]
fn what_the_list_leaves_out_is_on_if_built_in_and_off_if_it_came_from_the_market() {
    let old = old("- id: timer\n  disabled: true\n");
    for on in ["@fuyu/ask", "@fuyu/center-pattern", "@fuyu/todos", "@fuyu/messages"] {
        assert_eq!(old.wanted(on), Some(true), "{on}");
    }
    for off in ["@fuyu/stock", "@fuyu/calculator", "@fuyu/teleprompter", "@fuyu/health-reminders", "@fuyu/timer", "@fuyu/weather", "@fuyu/file-search", "@fuyu/launcher"] {
        assert_eq!(old.wanted(off), Some(false), "{off}");
    }
}

#[test]
fn what_was_split_off_the_clipboard_follows_its_switch() {
    let off = old("- id: clipboard\n  disabled: true\n");
    let on = old("- id: clipboard\n");
    for plugin in ["@fuyu/clipboard-history", "@fuyu/snippets"] {
        assert_eq!((off.wanted(plugin), on.wanted(plugin)), (Some(false), Some(true)), "{plugin}");
    }
}

#[test]
fn a_plugin_made_of_several_stays_on_while_one_of_them_was_on() {
    let old = old("- id: system-levels\n  disabled: true\n- id: caps-lock\n  disabled: true\n- id: device-events\n  disabled: true\n");
    assert_eq!(old.wanted("@fuyu/system-indicators"), Some(true));
    assert_eq!(old.wanted("@fuyu/devices"), Some(true));
    assert_eq!(old.settings("@fuyu/system-indicators").collect::<Vec<_>>(), [("levelPopup", false), ("capsLock", false)]);
    assert_eq!(old.settings("@fuyu/devices").collect::<Vec<_>>(), [("deviceAlerts", false)]);
    assert_eq!(old.settings("@fuyu/system-monitor").collect::<Vec<_>>(), [("showOnBar", false)]);
}

#[test]
fn notices_of_other_apps_count_only_when_the_list_names_them() {
    assert_eq!(old("- id: messages\n  disabled: true\n").wanted("@fuyu/messages"), Some(false));
    assert_eq!(old("- id: messages\n  disabled: true\n- id: app-notices\n  config:\n    apps: \"[]\"\n").wanted("@fuyu/messages"), Some(true));
}

#[test]
fn reminders_to_rest_that_were_running_keep_the_plugin_on() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join(".fuyu");
    fs::create_dir_all(home.join(PLUGINS)).unwrap();
    fs::write(home.join("settings.json"), "{}").unwrap();
    fs::write(home.join(PLUGINS).join(LIST), "[]\n").unwrap();
    let install = Install { asked: Some(home.to_string_lossy().into_owned()), ..Install::default() };
    let wanted = || read(&install).unwrap().unwrap().wanted("@fuyu/health-reminders");
    assert_eq!(wanted(), Some(false));
    let snapshot = crate::settings::Document::empty("2026-12-01T00:00:00Z");
    let mut running = snapshot.clone();
    running.set(BREAK_REMINDERS, r#"{"enabled":true}"#);
    fs::write(home.join("settings.json"), running.to_bytes().unwrap()).unwrap();
    assert_eq!(wanted(), Some(true));
}

#[test]
fn a_list_that_is_not_the_old_shape_is_not_guessed_at() {
    assert_eq!(parsed("[{ id: timer, disabled: true }]\n"), None);
    assert_eq!(parsed("plugins:\n  - id: timer\n"), None);
    assert!(parsed("# mine\n\n").is_some());
}

#[test]
fn without_a_list_nothing_is_known() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join(".fuyu");
    fs::create_dir_all(home.join(PLUGINS)).unwrap();
    fs::write(home.join("settings.json"), "{}").unwrap();
    let install = Install { asked: Some(home.to_string_lossy().into_owned()), ..Install::default() };
    assert_eq!(read(&install).unwrap(), None);
    fs::write(home.join(PLUGINS).join(LIST), "\u{feff}- id: ask\r\n  disabled: true\r\n").unwrap();
    assert_eq!(read(&install).unwrap().unwrap().wanted("@fuyu/ask"), Some(false));
}

#[test]
fn the_plugins_that_are_off_at_first_say_so() {
    for manifest in [
        include_str!("../../../../plugins/agent-usage/Cargo.toml"),
        include_str!("../../../../plugins/center-pattern/Cargo.toml"),
        include_str!("../../../../plugins/health-reminders/Cargo.toml"),
        include_str!("../../../../plugins/mobile-bridge/Cargo.toml"),
        include_str!("../../../../plugins/off-work-countdown/Cargo.toml"),
        include_str!("../../../../plugins/ssh-hosts/Cargo.toml"),
        include_str!("../../../../plugins/stock/Cargo.toml"),
    ] {
        assert!(manifest.lines().any(|line| line.trim() == "off_at_first = true"), "{manifest}");
    }
}

#[test]
fn json_and_readable_blocks_win_over_saved_switches_and_bad_entries_use_the_spare() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    let list = home.join(PLUGINS).join(LIST);
    fs::create_dir_all(home.join(PLUGINS)).unwrap();
    fs::write(home.join("todos.json"), "{}").unwrap();
    fs::write(home.join(PLUGINS).join("builtin-switches.json"),
        r#"{"version":1,"plugins":{"timer":{"enabled":true},"ask":{"enabled":false}}}"#).unwrap();
    let install = Install { asked: Some(home.to_string_lossy().into_owned()), ..Install::default() };
    for text in [r#"[{"id":"timer","disabled":true},{"id":"ask","disabled":"?"}]"#,
                 "- id: timer\n  disabled: true\n- id: ask\n  disabled: ?"] {
        fs::write(&list, text).unwrap();
        let switches = read(&install).unwrap().unwrap();
        assert_eq!(switches.wanted("@fuyu/timer"), Some(false));
        assert_eq!(switches.wanted("@fuyu/ask"), Some(false));
    }
    fs::write(&list, "[{").unwrap();
    assert_eq!(read(&install).unwrap().unwrap().wanted("@fuyu/ask"), Some(false));
}

#[test]
fn escaped_quotes_in_config_and_commented_empty_json_list_remain_intact() {
    let notices = "- id: messages\n  disabled: true\n- id: app-notices\n  config:\n    apps: \"[{\\\"id\\\":\\\"com.example.app\\\",\\\"name\\\":\\\"Demo\\\"}]\"\n";
    let (switches, intact) = list(notices).unwrap();
    assert!(intact);
    assert!(readable(notices));
    assert_eq!(switches.wanted("@fuyu/messages"), Some(true));

    for empty in ["# generated by fuyu\n[]\n", "---\n# comment\n[] # empty\n"] {
        let (switches, intact) = list(empty).unwrap();
        assert!(intact, "{empty:?}");
        assert!(readable(empty), "{empty:?}");
        assert_eq!(switches.wanted("@fuyu/messages"), Some(true), "{empty:?}");
    }
}

#[test]
fn sync_and_local_api_follow_their_old_switches() {
    let default_list = old("- id: timer\n");
    assert_eq!(default_list.wanted("@fuyu/sync"), Some(true));
    assert_eq!(default_list.wanted("@fuyu/local-api"), Some(false));

    let explicit = old("- id: sync\n  disabled: true\n- id: local-api\n  disabled: false\n");
    assert_eq!(explicit.wanted("@fuyu/sync"), Some(false));
    assert_eq!(explicit.wanted("@fuyu/local-api"), Some(true));
}
