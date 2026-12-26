use std::{ffi::OsString, path::Path};

use serde_json::{json, Value};

use super::{
    cli::{self, Command, EXIT_BAD_INPUT, EXIT_USAGE},
    export, format,
    open::ProfileOpen,
    rules,
};

fn temp_home(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-profile-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("plugins-v3/packages/@fuyu/weather")).unwrap();
    dir
}

fn settings_file(keys: Value) -> String {
    let keys: serde_json::Map<String, Value> = keys.as_object().unwrap().iter().map(|(key, value)| (key.clone(), Value::String(if value.is_string() { value.as_str().unwrap().to_owned() } else { value.to_string() }))).collect();
    json!({ "app": "fuyu", "version": 1, "exportedAt": "2026-12-11T00:00:00Z", "keys": keys }).to_string()
}

fn args(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

#[test]
fn export_keeps_the_workflow_and_leaves_this_computer_behind() {
    let home = temp_home("export");
    let roster = json!([
        { "id": "@fuyu/weather", "source": "market", "enabled": false, "config": { "city": "上海", "apiKey": "k-123" } },
        { "id": "@ann/hand", "source": "manual", "enabled": true, "config": { "x": 1 } },
        { "id": "not-a-plugin", "source": "market", "enabled": true }
    ]);
    let keys = json!({
        "fuyu-settings": { "appearanceMode": "dark", "islandMonitor": "\\\\.\\DISPLAY2", "lyricsFolder": "C:\\Lyrics", "panelWidth": 420 },
        "fuyu-locale": "zh-CN",
        "fuyu-island-pages": { "version": 1, "order": ["todo", "fuyu"], "hidden": [] },
        "fuyu-save-directory": "C:\\Users\\me\\Pictures",
        "fuyu-update-channel": "beta",
        "fuyu-qq-mail-settings": { "email": "me@example.com" },
        "fuyu-daily-widgets": { "version": 1, "note": "private" },
        "fuyu-agent-push": { "enabled": true, "server": "https://push.example", "relayToken": "t" },
        "fuyu-market-plugins": roster
    });
    std::fs::write(home.join("settings.json"), settings_file(keys)).unwrap();
    std::fs::write(home.join("plugins-v3/packages/@fuyu/weather/package.json"), r#"{ "name": "@fuyu/weather", "version": "1.4.2" }"#).unwrap();
    std::fs::write(home.join("plugins-v3/plugins.yml"), "- id: calendar\n  disabled: true\n- id: messages\n  config:\n    mail: false\n").unwrap();
    std::fs::write(home.join("plugins-v3/keybindings.json"), r#"{ "@fuyu/weather": { "refresh": "Ctrl+Alt+W" } }"#).unwrap();

    let profile = export::build(&home, "0.3.20", "2026-12-11T08:00:00Z").unwrap();

    assert_eq!(profile["format"], "fuyu-profile");
    assert_eq!(profile["version"], 1);
    assert_eq!(profile["from"]["app"], "0.3.20");
    assert_eq!(
        profile["plugins"],
        json!([
            { "id": "@ann/hand", "source": "manual", "enabled": true },
            { "id": "@fuyu/weather", "source": "market", "enabled": false, "version": "^1.4.2", "config": { "city": "上海" } }
        ])
    );
    assert_eq!(profile["settings"]["fuyu-settings"], json!({ "appearanceMode": "dark", "panelWidth": 420 }));
    assert_eq!(profile["settings"]["fuyu-locale"], "zh-CN");
    assert_eq!(profile["settings"]["fuyu-island-pages"]["order"], json!(["todo", "fuyu"]));
    assert_eq!(profile["settings"]["fuyu-agent-push"], json!({ "enabled": true }));
    for gone in ["fuyu-save-directory", "fuyu-update-channel", "fuyu-qq-mail-settings", "fuyu-daily-widgets", "fuyu-market-plugins"] {
        assert!(profile["settings"].get(gone).is_none(), "{gone} should stay on this computer");
    }
    let left_out: Vec<&str> = profile["machineSpecific"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    for item in ["fuyu-save-directory", "fuyu-update-channel", "fuyu-qq-mail-settings", "fuyu-daily-widgets", "fuyu-settings.islandMonitor", "fuyu-settings.lyricsFolder", "fuyu-agent-push.server"] {
        assert!(left_out.contains(&item), "machineSpecific should list {item}: {left_out:?}");
    }
    assert_eq!(profile["builtins"]["calendar"], json!({ "enabled": false }));
    assert_eq!(profile["builtins"]["messages"], json!({ "enabled": true, "config": { "mail": false } }));
    assert_eq!(profile["shortcuts"]["plugins"]["@fuyu/weather"]["refresh"], "Ctrl+Alt+W");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_written_file_is_stable_and_reads_back_unchanged() {
    let home = temp_home("render");
    std::fs::write(home.join("settings.json"), settings_file(json!({ "fuyu-settings": { "zeta": 1, "alpha": { "b": 2, "a": 1 } } }))).unwrap();
    let first = format::render(&export::build(&home, "1.0.0", "2026-12-11T08:00:00Z").unwrap()).unwrap();
    let second = format::render(&export::build(&home, "1.0.0", "2026-12-11T08:00:00Z").unwrap()).unwrap();
    assert_eq!(first, second);
    assert!(first.ends_with("}\n"));
    assert!(first.find("\"alpha\"").unwrap() < first.find("\"zeta\"").unwrap());
    assert!(first.find("\"builtins\"").unwrap() < first.find("\"settings\"").unwrap());
    assert_eq!(format::render(&format::parse(&first).unwrap()).unwrap(), first);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn export_without_a_settings_file_fails_instead_of_writing_half_a_profile() {
    let home = temp_home("empty");
    assert_eq!(export::build(&home, "1.0.0", "now").unwrap_err().code(), "profile.noSettings");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn reading_a_profile_rejects_what_is_not_one() {
    assert_eq!(format::parse("not json").unwrap_err().code(), "profile.notJson");
    assert_eq!(format::parse(r#"{ "app": "fuyu", "keys": {} }"#).unwrap_err().code(), "profile.notProfile");
    assert_eq!(format::parse(r#"{ "format": "fuyu-profile" }"#).unwrap_err().code(), "profile.notProfile");
    assert_eq!(format::parse(r#"{ "format": "fuyu-profile", "version": 2 }"#).unwrap_err().code(), "profile.newerVersion");
    let huge = format!(r#"{{ "format": "fuyu-profile", "version": 1, "pad": "{}" }}"#, "x".repeat(format::MAX_BYTES));
    assert_eq!(format::parse(&huge).unwrap_err().code(), "profile.tooLarge");
}

#[test]
fn reading_a_hand_edited_profile_still_drops_machine_items_and_secrets() {
    let text = json!({
        "format": "fuyu-profile",
        "version": 1,
        "plugins": [
            { "id": "@fuyu/weather", "version": "^1.4.0", "enabled": true, "config": { "city": "Paris", "token": "x" } },
            { "id": "@Bad/Name", "enabled": true },
            { "id": "@fuyu/weather", "enabled": false }
        ],
        "builtins": { "todos": { "enabled": false, "config": { "password": "p", "sound": "bell" } }, "Bad Id": { "enabled": true } },
        "settings": { "fuyu-settings": { "islandMonitor": "x", "fontScale": 1.2 }, "fuyu-save-directory": "/tmp", "other": "x", "fuyu-flag": true },
        "shortcuts": { "plugins": { "@fuyu/weather": { "refresh": "Cmd+R" } } },
        "signature": { "alg": "ed25519", "value": "abc" }
    })
    .to_string();
    let profile = format::parse(&text).unwrap();
    assert_eq!(profile["plugins"], json!([{ "id": "@fuyu/weather", "source": "market", "enabled": true, "version": "^1.4.0", "config": { "city": "Paris" } }]));
    assert_eq!(profile["builtins"], json!({ "todos": { "enabled": false, "config": { "sound": "bell" } } }));
    assert_eq!(profile["settings"], json!({ "fuyu-settings": { "fontScale": 1.2 } }));
    assert_eq!(profile["shortcuts"]["plugins"]["@fuyu/weather"]["refresh"], "Cmd+R");
    assert_eq!(profile["signature"]["alg"], "ed25519");
}

#[test]
fn plugin_paths_and_commands_stay_behind_and_are_listed_when_exporting_and_reading() {
    let config = json!({ "city": "Paris", "cliPath": "/opt/cc", "startCommand": "cc run", "server": "https://a.example" });
    let home = temp_home("plugin-config");
    let roster = json!([{ "id": "@fuyu/weather", "source": "market", "enabled": true, "config": config.clone(), "configLocal": ["notes"] }]);
    std::fs::write(home.join("settings.json"), settings_file(json!({ "fuyu-market-plugins": roster }))).unwrap();
    let exported = export::build(&home, "1.0.0", "now").unwrap();
    assert_eq!(exported["plugins"][0]["config"], json!({ "city": "Paris", "server": "https://a.example" }));
    assert_eq!(exported["plugins"][0]["configLocal"], json!(["cliPath", "notes", "startCommand"]));
    assert_eq!(exported["machineSpecific"], json!(["plugins.@fuyu/weather.cliPath", "plugins.@fuyu/weather.notes", "plugins.@fuyu/weather.startCommand"]));
    let _ = std::fs::remove_dir_all(&home);

    let old = json!({ "format": "fuyu-profile", "version": 1, "plugins": [{ "id": "@fuyu/weather", "enabled": true, "config": config }] });
    let read = format::parse(&old.to_string()).unwrap();
    assert_eq!(read["plugins"][0]["config"], json!({ "city": "Paris", "server": "https://a.example" }));
    assert_eq!(read["machineSpecific"], json!(["plugins.@fuyu/weather.cliPath", "plugins.@fuyu/weather.startCommand"]));
    assert_eq!(format::parse(&read.to_string()).unwrap(), read);
}

#[test]
fn a_profile_never_carries_launch_paths_proxies_or_local_grants_for_builtins() {
    let text = json!({
        "format": "fuyu-profile",
        "version": 1,
        "builtins": {
            "cc-connect": { "enabled": true, "config": { "run": true, "path": "\\\\host\\share\\cc.exe" } },
            "claude-usage": { "enabled": true, "config": { "proxy": "http://p", "askAnthropic": true, "intervalMinutes": 10 } },
            "local-api": { "enabled": true, "config": { "allowWrite": true, "allowNotify": true } },
            "ssh-tunnel": { "enabled": true, "config": { "localProxy": "custom", "customPort": 9999 } },
            "agents": { "enabled": true, "config": { "hookCommand": "x", "editorPath": "/bin/x", "proxyUrl": "http://p", "density": "compact" } }
        }
    })
    .to_string();
    let profile = format::parse(&text).unwrap();
    assert_eq!(profile["builtins"]["cc-connect"], json!({ "enabled": true }));
    assert_eq!(profile["builtins"]["claude-usage"], json!({ "enabled": true, "config": { "intervalMinutes": 10 } }));
    assert_eq!(profile["builtins"]["local-api"], json!({ "enabled": true }));
    assert_eq!(profile["builtins"]["ssh-tunnel"], json!({ "enabled": true }));
    assert_eq!(profile["builtins"]["agents"], json!({ "enabled": true, "config": { "density": "compact" } }));
    let left_out: Vec<&str> = profile["machineSpecific"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    for key in ["builtins.cc-connect.path", "builtins.cc-connect.run", "builtins.claude-usage.proxy", "builtins.local-api.allowWrite", "builtins.ssh-tunnel.customPort", "builtins.agents.hookCommand"] {
        assert!(left_out.contains(&key), "{key}");
    }
    let mut kept = Vec::new();
    let entry = format::builtin_entry("cc-connect", true, json!({ "run": true, "path": "/opt/cc" }).as_object().unwrap(), &mut kept).unwrap();
    assert_eq!(entry, json!({ "enabled": true }));
    kept.sort();
    assert_eq!(kept, vec!["builtins.cc-connect.path".to_string(), "builtins.cc-connect.run".to_string()]);
}

#[test]
fn cookies_authorization_headers_webhooks_and_private_keys_are_left_out_like_passwords() {
    let text = json!({
        "format": "fuyu-profile",
        "version": 1,
        "plugins": [{ "id": "@fuyu/weather", "enabled": true, "config": { "city": "Paris", "Cookie": "a", "authorization": "b", "bearerValue": "c", "webhook_url": "d", "privateKey": "e", "accessKeyId": "f" } }]
    })
    .to_string();
    let profile = format::parse(&text).unwrap();
    assert_eq!(profile["plugins"][0]["config"], json!({ "city": "Paris" }));
}

#[test]
fn version_ranges_follow_semver_with_an_optional_caret_or_tilde() {
    for good in ["1.2.3", "^1.2.3", "~0.3.17-beta.1", "^2.0.0+build.5"] {
        assert!(rules::is_version_range(good), "{good}");
    }
    for bad in ["1.2", "^1.x.0", "latest", ">=1.0.0", "1.2.3 || 2", ""] {
        assert!(!rules::is_version_range(bad), "{bad}");
    }
    assert_eq!(rules::caret("1.4.2").as_deref(), Some("^1.4.2"));
}

#[test]
fn the_command_line_reads_the_three_commands() {
    let cwd = Path::new("/work");
    assert_eq!(
        cli::parse(&args(&["profile", "export", "me.fuyu-profile", "--force"]), Some(cwd)),
        Some(Ok(Command::Export { file: cwd.join("me.fuyu-profile"), force: true }))
    );
    assert_eq!(cli::parse(&args(&["profile", "apply", "me.fuyu-profile"]), Some(cwd)), Some(Ok(Command::Hand(ProfileOpen::File(cwd.join("me.fuyu-profile"))))));
    assert_eq!(
        cli::parse(&args(&["profile", "apply", "https://example.com/me.fuyu-profile"]), None),
        Some(Ok(Command::Hand(ProfileOpen::Url("https://example.com/me.fuyu-profile".into()))))
    );
    assert_eq!(cli::parse(&args(&["plugins", "install", "@fuyu/weather"]), None), Some(Ok(Command::Hand(ProfileOpen::Install("@fuyu/weather".into())))));
    assert_eq!(cli::parse(&args(&["profile", "--help"]), None), Some(Ok(Command::Help)));
}

#[test]
fn the_command_line_says_what_is_wrong_with_an_exit_code() {
    let code = |words: &[&str]| cli::parse(&args(words), None).and_then(Result::err).map(|failure| failure.code);
    assert_eq!(code(&["profile"]), Some(EXIT_USAGE));
    assert_eq!(code(&["profile", "export"]), Some(EXIT_USAGE));
    assert_eq!(code(&["profile", "export", "a", "b"]), Some(EXIT_USAGE));
    assert_eq!(code(&["profile", "sync"]), Some(EXIT_USAGE));
    assert_eq!(code(&["profile", "apply", "http://example.com/x"]), Some(EXIT_BAD_INPUT));
    assert_eq!(code(&["profile", "apply", "https://user:pw@example.com/x"]), Some(EXIT_BAD_INPUT));
    assert_eq!(code(&["plugins", "install", "weather"]), Some(EXIT_BAD_INPUT));
    assert_eq!(code(&["plugins", "remove", "@fuyu/weather"]), Some(EXIT_USAGE));
}

#[test]
fn other_launch_arguments_are_left_to_the_island() {
    for words in [vec![], vec!["fuyu://market/install/@fuyu/weather"], vec!["--uninstall-cleanup"], vec!["C:\\Downloads\\x.fuyuaction"]] {
        assert_eq!(cli::parse(&args(&words), None), None, "{words:?}");
    }
    assert_eq!(super::find_in_args(["profile", "export", "x"], None), None);
}
