use serde_json::json;

use super::{allows, bound_connection, is_plugin_window, issued_for, takes_main_token, token_request, PLUGIN_WINDOW_COMMANDS};
use crate::plugin_kernel::HostConnection;

macro_rules! command_names {
    ($($command:path),* $(,)?) => {
        vec![$({
            let _ = $command;
            stringify!($command).rsplit("::").next().unwrap_or_default().trim().to_string()
        }),*]
    };
}

#[test]
fn plugin_windows_only_reach_the_commands_their_shell_uses() {
    for command in [
        "get_clipboard_history",
        "export_clipboard_history",
        "screenshot_history",
        "set_plugin_trusted",
        "save_settings_changes",
        "read_settings_file",
        "tray_menu_action",
        "quit_island",
    ] {
        assert!(!allows("plugin-window-1", command), "{command} should be refused in a plugin window");
        assert!(allows("main", command));
        assert!(allows("settings", command));
    }
    for command in PLUGIN_WINDOW_COMMANDS {
        assert!(allows("plugin-window-7", command));
    }
}

#[test]
fn only_plugin_window_labels_are_restricted() {
    assert!(is_plugin_window("plugin-window-1"));
    assert!(!is_plugin_window("plugin-try-1"));
    assert!(!is_plugin_window("desktop-widgets-1"));
    assert!(!is_plugin_window("main"));
}

#[test]
fn every_allowed_command_is_a_registered_command() {
    let mut names = command_names![
        crate::plugin_kernel::window_ipc::close_plugin_window,
        crate::mail::copy_message_text,
        crate::plugin_kernel::builtins::get_builtin_plugins,
        crate::platform_support::get_platform_support,
        crate::plugin_kernel::get_plugin_host_connection,
        crate::system::accent_color::get_windows_accent_color,
        crate::settings_window::open_settings_window,
        crate::custom_fonts::read_custom_font_file,
        crate::home_dir::commands::report_frontend_error,
        crate::plugin_kernel::window_ipc::set_plugin_window_waiting,
    ];
    names.sort();
    let mut allowed = PLUGIN_WINDOW_COMMANDS.iter().map(|name| (*name).to_string()).collect::<Vec<_>>();
    allowed.sort();
    assert_eq!(names, allowed);
}

#[test]
fn a_plugin_window_never_gets_the_main_token() {
    let main = || HostConnection {
        enabled: true,
        port: Some(51234),
        token: Some("main-token".to_owned()),
        generation: Some(3),
        ..HostConnection::default()
    };
    let owner = || Some(json!({ "plugin": "@ann/demo", "windowId": "panel" }));

    let bound = bound_connection(main(), owner(), |params| {
        assert_eq!(params, json!({ "plugin": "@ann/demo", "windowId": "panel" }));
        Ok(json!({ "port": 51234, "token": "window-token" }))
    });
    assert_eq!(bound, HostConnection { token: Some("window-token".to_owned()), ..main() });

    let refused = [
        (None, Ok(json!({ "token": "window-token" }))),
        (owner(), Err("timeout".to_owned())),
        (owner(), Ok(json!({}))),
        (owner(), Ok(json!({ "token": "main-token" }))),
    ];
    for (owner, answer) in refused {
        let connection = bound_connection(main(), owner, |_| answer);
        assert_eq!(connection, HostConnection { token: None, ..main() });
    }

    let starting = HostConnection { enabled: true, ..HostConnection::default() };
    assert_eq!(bound_connection(starting.clone(), owner(), |_| panic!("the host is not ready")), starting);
}

#[test]
fn a_token_from_another_generation_or_for_a_released_window_is_thrown_away() {
    let answer = || json!({ "port": 51234, "token": "window-token" });
    assert_eq!(issued_for(Some(3), Some(3), true, answer()), Ok(answer()));
    for (before, after, still_owned) in [(Some(3), Some(4), true), (Some(3), None, true), (None, None, true), (Some(3), Some(3), false)] {
        assert!(issued_for(before, after, still_owned, answer()).is_err());
    }
}

#[test]
fn only_the_listed_windows_get_the_main_token() {
    for label in ["main", "side-left", "side-right", "settings", "onboarding", "clipboard", "translation", "screenshot-0", "screenshot-12"] {
        assert!(takes_main_token(label), "{label} works with the plugin host as Fuyu itself");
    }
    for label in [
        "desktop-widgets",
        "desktop-widgets-0",
        "desktop-widgets-2",
        "plugin-window-1",
        "plugin-try-1",
        "pin-1",
        "clipboard-preview",
        "tray-menu",
        "taskbar-lyrics",
        "drag-grid",
        "screenshot-",
        "screenshot-x",
        "settings-2",
        "Main",
        "something-new",
        "",
    ] {
        assert!(!takes_main_token(label), "{label} must not get the main token");
    }
}

#[test]
fn a_window_asks_for_a_token_that_names_what_runs_in_it() {
    let unused = |label: &str| -> Option<(String, String)> { panic!("{label} is not a plugin window") };
    assert_eq!(token_request("desktop-widgets-2", unused), Some(json!({ "window": "desktop", "windowId": "desktop-widgets-2" })));
    for label in ["plugin-try-1", "pin-1", "tray-menu", "something-new"] {
        assert_eq!(token_request(label, unused), None);
    }
    let found = |_: &str| Some(("@ann/demo".to_owned(), "panel".to_owned()));
    assert_eq!(token_request("plugin-window-1", found), Some(json!({ "plugin": "@ann/demo", "windowId": "panel" })));
    assert_eq!(token_request("plugin-window-9", |_| None), None);
}

#[test]
fn a_plugin_window_sees_which_builtins_are_on_but_not_their_settings() {
    use crate::plugin_kernel::builtins::{visible_to, BuiltinPlugin, Kind};

    let plugins = || {
        vec![BuiltinPlugin {
            id: "cc-connect".to_owned(),
            kind: Kind::Builtin,
            enabled: true,
            superseded_by: Some("@fuyu/other".to_owned()),
            retired: true,
            background: Vec::new(),
            config: json!({ "path": "/opt/cc-connect" }).as_object().cloned().expect("config"),
        }]
    };
    let seen = visible_to("plugin-window-1", plugins());
    assert!(seen[0].config.is_empty());
    assert_eq!((seen[0].id.as_str(), seen[0].enabled, seen[0].retired), ("cc-connect", true, true));
    assert_eq!(seen[0].superseded_by.as_deref(), Some("@fuyu/other"));
    assert_eq!(visible_to("settings", plugins()), plugins());
}
