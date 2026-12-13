use super::{is_restricted_app, ref_name, ComputerErrorCode, RefTable};
use crate::computer_control::{Bounds, NativeNode, NativeWindow};

fn window(pid: u32, app_name: &str, bundle_or_exe: &str) -> NativeWindow {
    NativeWindow {
        id: 7,
        pid,
        app_name: app_name.to_owned(),
        bundle_or_exe: bundle_or_exe.to_owned(),
        title: String::new(),
        bounds: Bounds::default(),
        focused: false,
        minimized: false,
    }
}

fn at(id: u64) -> NativeWindow {
    NativeWindow { id, ..window(1, "Code", "") }
}

fn node(path: &[u32], role: &str, name: &str) -> NativeNode {
    NativeNode {
        path: path.to_vec(),
        role: role.to_owned(),
        name: name.to_owned(),
        value: None,
        bounds: Bounds::default(),
        actions: vec!["press".to_owned()],
        enabled: true,
        focused: false,
        identity: None,
    }
}

#[test]
fn hard_blacklist_covers_password_managers_system_prompts_and_fuyu_itself() {
    let own = 4242;
    for (name, path) in [
        ("1Password", "/Applications/1Password.app"),
        ("Bitwarden", "C:\\Program Files\\Bitwarden\\Bitwarden.exe"),
        ("KeePassXC", "/Applications/KeePassXC.app"),
        ("KeePass", "C:\\Program Files\\KeePass Password Safe 2\\KeePass.exe"),
        ("Enpass", "/Applications/Enpass.app"),
        ("Keychain Access", "/System/Applications/Utilities/Keychain Access.app"),
        ("System Settings", "/System/Applications/System Settings.app"),
        ("consent", "C:\\Windows\\System32\\consent.exe"),
        ("CredentialUIBroker", "C:\\Windows\\System32\\CredentialUIBroker.exe"),
        ("Passwords", "/System/Applications/Passwords.app"),
    ] {
        assert!(is_restricted_app(&window(1, name, path), own), "{name} must be blocked");
    }
    assert!(is_restricted_app(&window(own, "Fuyu", "/Applications/Fuyu.app"), own));
    assert!(is_restricted_app(&window(2, "钥匙串访问", ""), own));
    for (name, path) in [
        ("Code", "/Applications/Visual Studio Code.app"),
        ("Claude", "C:\\Users\\me\\AppData\\Local\\AnthropicClaude\\claude.exe"),
        ("Antigravity", "/Applications/Antigravity.app"),
    ] {
        assert!(!is_restricted_app(&window(3, name, path), own), "{name} must stay allowed");
    }
}

#[test]
fn refs_resolve_only_in_the_latest_generation_of_the_same_plugin_and_window() {
    let mut table = RefTable::new();
    let nodes = [node(&[0], "button", "Send"), node(&[0, 2], "textField", "Message")];
    let first = table.record("@a/x", &at(7), &nodes);
    let target = table.resolve("@a/x", &first, 7, &ref_name(1)).expect("resolves");
    assert_eq!(target.path, vec![0, 2]);
    assert_eq!(target.role, "textField");

    assert_eq!(table.resolve("@a/x", &first, 7, "@e9"), Err(ComputerErrorCode::StaleRef));
    assert_eq!(table.resolve("@a/x", &first, 7, "e1"), Err(ComputerErrorCode::StaleRef));
    assert_eq!(table.resolve("@a/x", &first, 8, "@e1"), Err(ComputerErrorCode::StaleRef));
    assert_eq!(table.resolve("@b/y", &first, 7, "@e1"), Err(ComputerErrorCode::StaleRef));

    let second = table.record("@a/x", &at(7), &nodes[..1]);
    assert_ne!(first, second);
    assert_eq!(table.resolve("@a/x", &first, 7, "@e1"), Err(ComputerErrorCode::StaleRef));
    assert!(table.resolve("@a/x", &second, 7, "@e1").is_ok());

    assert_eq!(table.forget_plugin("@a/x"), 1);
    assert_eq!(table.resolve("@a/x", &second, 7, "@e1"), Err(ComputerErrorCode::StaleRef));
}

#[test]
fn ref_table_keeps_a_bounded_number_of_generations() {
    let mut table = RefTable::new();
    let nodes = [node(&[0], "button", "Go")];
    let oldest = table.record("@a/x", &at(1), &nodes);
    for window in 2..40 {
        table.record("@a/x", &at(window), &nodes);
    }
    assert_eq!(table.resolve("@a/x", &oldest, 1, "@e1"), Err(ComputerErrorCode::StaleRef));
    table.forget_all();
}

#[test]
fn error_codes_serialize_as_the_contract_strings() {
    for code in [
        ComputerErrorCode::StaleRef,
        ComputerErrorCode::ScreenLocked,
        ComputerErrorCode::RestrictedApp,
        ComputerErrorCode::NoPermission,
        ComputerErrorCode::RateLimited,
    ] {
        assert_eq!(serde_json::to_value(code).expect("serializes"), serde_json::json!(code.as_str()));
    }
}
