use std::collections::BTreeMap;

use super::{
    apply_registered, clear, matches_when_apps, merge_conflicts, prepare, resolve_fire_mode,
    selection_capture, snapshot_counts, sync_hotkeys, FireMode, PluginHotkeyBindings,
    PluginHotkeySpec,
};

fn spec(plugin_id: &str, command: &str, shortcut: &str) -> PluginHotkeySpec {
    PluginHotkeySpec {
        plugin_id: plugin_id.to_owned(),
        command: command.to_owned(),
        shortcut: shortcut.to_owned(),
        focus_island: None,
        capture_selection: None,
        when_apps: None,
    }
}

#[test]
fn invalid_and_duplicate_shortcuts_are_reported_per_plugin_while_empty_ones_are_ignored() {
    let (wanted, conflicts) = prepare(&[
        spec("alpha", "open", "ctrl + shift + p"),
        spec("beta", "toggle", "Control+Shift+P"),
        spec("beta", "bad", "NotAShortcut"),
        spec("beta", "no-modifier", "K"),
        spec("gamma", "unbound", "   "),
        spec("", "missing-plugin", "Ctrl+Alt+M"),
        spec("gamma", "", "Ctrl+Alt+N"),
        spec("gamma", "run", "Ctrl+Alt+G"),
    ]);
    assert_eq!(wanted.len(), 2);
    assert_eq!((wanted[0].plugin_id.as_str(), wanted[0].command.as_str(), wanted[0].label.as_str()), ("alpha", "open", "Ctrl+Shift+P"));
    assert_eq!((wanted[1].plugin_id.as_str(), wanted[1].command.as_str(), wanted[1].label.as_str()), ("gamma", "run", "Ctrl+Alt+G"));
    let mut expected = BTreeMap::new();
    expected.insert("beta".to_owned(), vec!["Ctrl+Shift+P".to_owned(), "NotAShortcut".to_owned(), "K".to_owned()]);
    assert_eq!(conflicts, expected);
}

#[test]
fn os_rejected_shortcuts_merge_into_conflicts_without_duplicates() {
    let (wanted, mut conflicts) = prepare(&[
        spec("alpha", "one", "Ctrl+Alt+1"),
        spec("alpha", "two", "Ctrl+Alt+2"),
        spec("alpha", "dup", "Ctrl+Alt+1"),
        spec("beta", "three", "Ctrl+Alt+3"),
    ]);
    let (registered, os_conflicts) = apply_registered(wanted, |binding, _| binding.label != "Ctrl+Alt+2");
    merge_conflicts(&mut conflicts, os_conflicts);
    assert_eq!(registered.len(), 2);
    assert_eq!(registered[0].command, "one");
    assert_eq!(registered[1].plugin_id, "beta");
    assert_eq!(
        conflicts.get("alpha").map(Vec::as_slice),
        Some(&["Ctrl+Alt+1".to_owned(), "Ctrl+Alt+2".to_owned()][..]),
    );
    assert!(!conflicts.contains_key("beta"));
}

#[test]
fn sync_and_clear_update_and_reset_tracked_hotkey_state() {
    clear();
    let result = sync_hotkeys(PluginHotkeyBindings(vec![
        spec("notes", "quickCapture", "Ctrl+Shift+N"),
        spec("notes", "conflict", "Ctrl+Shift+N"),
        spec("clock", "toggle", "BadKey"),
    ]));
    assert_eq!(result.conflicts.get("notes").map(Vec::as_slice), Some(&["Ctrl+Shift+N".to_owned()][..]));
    assert_eq!(result.conflicts.get("clock").map(Vec::as_slice), Some(&["BadKey".to_owned()][..]));
    let (wanted, registered, stored_conflicts) = snapshot_counts();
    assert_eq!((wanted, registered), (1, 1));
    assert_eq!(stored_conflicts, result.conflicts);

    clear();
    let (wanted_after, registered_after, conflicts_after) = snapshot_counts();
    assert_eq!((wanted_after, registered_after), (0, 0));
    assert!(conflicts_after.is_empty());
}

#[test]
fn text_actions_capture_the_selection_without_taking_focus_while_the_selection_bar_takes_it() {
    assert_eq!(selection_capture("text-actions", "open"), Some(true));
    assert_eq!(selection_capture("actions", "text:local/ab12cd34"), Some(false));
    assert_eq!(selection_capture("actions", "run:local/ab12cd34"), None);
    assert_eq!(selection_capture("@someone/actions", "text:x"), None);
    assert_eq!(selection_capture("search", "open"), None);
}

#[test]
fn declared_hotkey_flags_and_when_apps_unify_with_builtin_defaults() {
    let mut custom = spec("@alice/reader", "translate", "Ctrl+Shift+Y");
    custom.focus_island = Some(true);
    custom.capture_selection = Some(true);
    custom.when_apps = Some(vec![" Code ".to_owned(), "code".to_owned(), "Safari.app".to_owned(), "".to_owned()]);

    let builtin_search = spec("search", "open", "Ctrl+Alt+Space");
    let builtin_text = spec("text-actions", "open", "Alt+Shift+S");
    let builtin_action = spec("actions", "text:local/1234", "Alt+Shift+D");

    let (wanted, conflicts) = prepare(&[custom, builtin_search, builtin_text, builtin_action]);
    assert!(conflicts.is_empty());
    assert_eq!(wanted.len(), 4);
    assert_eq!(wanted[0].when_apps, vec!["Code".to_owned(), "Safari.app".to_owned()]);

    assert_eq!(
        resolve_fire_mode(&wanted[0]),
        FireMode {
            focus_island: true,
            capture_selection: true,
            builtin_selection: false,
        }
    );
    assert_eq!(
        resolve_fire_mode(&wanted[1]),
        FireMode {
            focus_island: true,
            capture_selection: false,
            builtin_selection: false,
        }
    );
    assert_eq!(
        resolve_fire_mode(&wanted[2]),
        FireMode {
            focus_island: true,
            capture_selection: true,
            builtin_selection: true,
        }
    );
    assert_eq!(
        resolve_fire_mode(&wanted[3]),
        FireMode {
            focus_island: false,
            capture_selection: true,
            builtin_selection: true,
        }
    );
}

#[test]
fn when_app_matching_is_case_insensitive_and_ignores_platform_suffixes() {
    let apps = vec!["Code".to_owned(), "Safari.app".to_owned(), "Notion.exe".to_owned()];
    assert!(matches_when_apps(&[], None));
    assert!(!matches_when_apps(&apps, None));
    assert!(matches_when_apps(&apps, Some(("code", Some("Code.exe")))));
    assert!(matches_when_apps(&apps, Some(("Safari", Some("Safari")))));
    assert!(matches_when_apps(&apps, Some(("Notion", Some("Notion.app")))));
    assert!(!matches_when_apps(&apps, Some(("Firefox", Some("firefox.exe")))));
}

#[test]
fn hotkey_selection_capture_rejects_ungranted_third_party_plugin() {
    let err = crate::plugin_kernel::selection::capture_for_hotkey("@alice/ungranted-hotkey-test").unwrap_err();
    assert_eq!(err.code, "permission-denied");
}
