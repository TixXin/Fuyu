use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use super::{gate_input, InputGate};
use crate::computer_control::{
    guards::ComputerErrorCode,
    keys::{parse_key, parse_modifiers, typed_text, Key, Modifiers, MAX_TYPED_CHARS},
    Bounds, NativeWindow,
};
use crate::plugin_kernel::system_control_grants::{GrantStore, SystemControlAuditOutcome, SystemControlScope, COMPUTER_RATE_LIMIT_MAX};

static COUNTER: AtomicU64 = AtomicU64::new(1);
const PLUGIN: &str = "@ann/snippets";
const OWN_PID: u32 = 9000;

struct TempGrantDir(PathBuf);

impl TempGrantDir {
    fn new() -> Self {
        let base = std::env::temp_dir();
        let _ = fs::create_dir_all(&base);
        let pid = std::process::id();
        loop {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("fuyu-input-grants-{pid}-{stamp}-{seq}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("failed to create temp grants dir {}: {error}", dir.display()),
            }
        }
    }
}

impl Drop for TempGrantDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn store() -> (TempGrantDir, GrantStore) {
    let dir = TempGrantDir::new();
    let store = GrantStore::load(dir.0.join("grants.json"));
    (dir, store)
}

fn window(app_name: &str, pid: u32) -> NativeWindow {
    NativeWindow {
        id: 5,
        pid,
        app_name: app_name.to_owned(),
        bundle_or_exe: format!("/Applications/{app_name}.app"),
        title: "draft".to_owned(),
        bounds: Bounds::default(),
        focused: true,
        minimized: false,
    }
}

fn gate(foreground: Option<&NativeWindow>) -> InputGate<'_> {
    InputGate { plugin_id: PLUGIN, restricted_host: false, foreground, locked: false, stopped: false, own_pid: OWN_PID, action: "typeText" }
}

#[test]
fn input_is_off_until_its_own_grant_and_desktop_control_does_not_cover_it() {
    let (_dir, mut store) = store();
    let notes = window("Notes", 42);
    assert_eq!(gate_input(&mut store, &gate(Some(&notes)), 1_000), Err(ComputerErrorCode::NoPermission));
    store.set_scope(PLUGIN, SystemControlScope::Computer, true, 1_000).expect("grant computer");
    assert_eq!(gate_input(&mut store, &gate(Some(&notes)), 2_000), Err(ComputerErrorCode::NoPermission));
    store.set_scope(PLUGIN, SystemControlScope::Input, true, 3_000).expect("grant input");
    assert_eq!(gate_input(&mut store, &gate(Some(&notes)), 4_000), Ok(()));
    let denied = &store.audit()[1];
    assert_eq!((denied.scope, denied.outcome, denied.target.as_deref()), (SystemControlScope::Input, SystemControlAuditOutcome::Denied, Some("Notes")));
}

#[test]
fn password_managers_fuyu_itself_the_lock_screen_and_the_stop_button_win_over_a_grant() {
    let (_dir, mut store) = store();
    store.set_scope(PLUGIN, SystemControlScope::Input, true, 1_000).expect("grant");
    let vault = window("1Password", 43);
    assert_eq!(gate_input(&mut store, &gate(Some(&vault)), 2_000), Err(ComputerErrorCode::RestrictedApp));
    let fuyu = window("Fuyu", OWN_PID);
    assert_eq!(gate_input(&mut store, &gate(Some(&fuyu)), 2_000), Err(ComputerErrorCode::RestrictedApp));
    let notes = window("Notes", 42);
    let locked = InputGate { locked: true, ..gate(Some(&notes)) };
    assert_eq!(gate_input(&mut store, &locked, 3_000), Err(ComputerErrorCode::ScreenLocked));
    let stopped = InputGate { stopped: true, ..gate(Some(&notes)) };
    assert_eq!(gate_input(&mut store, &stopped, 4_000), Err(ComputerErrorCode::NoPermission));
    let hand_installed = InputGate { restricted_host: true, ..gate(Some(&notes)) };
    assert_eq!(gate_input(&mut store, &hand_installed, 5_000), Err(ComputerErrorCode::NoPermission));
    assert_eq!(gate_input(&mut store, &gate(None), 6_000), Err(ComputerErrorCode::WindowGone));
    let outcomes: Vec<_> = store.audit().iter().map(|entry| entry.outcome).collect();
    assert!(outcomes.contains(&SystemControlAuditOutcome::RestrictedApp));
    assert!(outcomes.contains(&SystemControlAuditOutcome::ScreenLocked));
    assert!(outcomes.contains(&SystemControlAuditOutcome::Stopped));
    assert!(store.audit().iter().all(|entry| entry.scope == SystemControlScope::Input));
}

#[test]
fn input_shares_the_desktop_control_rate_budget() {
    let (_dir, mut store) = store();
    store.set_scope(PLUGIN, SystemControlScope::Input, true, 1_000).expect("grant");
    let notes = window("Notes", 42);
    for step in 0..COMPUTER_RATE_LIMIT_MAX {
        assert_eq!(gate_input(&mut store, &gate(Some(&notes)), 2_000 + step as i64), Ok(()));
    }
    assert_eq!(gate_input(&mut store, &gate(Some(&notes)), 3_000), Err(ComputerErrorCode::RateLimited));
}

#[test]
fn key_names_modifiers_and_typed_text_are_checked_before_anything_is_sent() {
    assert_eq!(parse_key("S"), Some(Key::Letter(b's')));
    assert_eq!(parse_key("7"), Some(Key::Digit(b'7')));
    assert_eq!(parse_key("ArrowLeft"), Some(Key::Left));
    assert_eq!(parse_key("F12"), Some(Key::Function(12)));
    assert_eq!(parse_key("F13"), None);
    assert_eq!(parse_key("CapsLock"), None);
    assert_eq!(parse_key("é"), None);
    assert_eq!(parse_modifiers(&["Ctrl".to_owned(), "cmd".to_owned()]), Some(Modifiers { ctrl: true, meta: true, ..Modifiers::default() }));
    assert_eq!(parse_modifiers(&["hyper".to_owned()]), None);
    assert_eq!(typed_text("你好\n\tok"), Some("你好\n\tok"));
    assert_eq!(typed_text(""), None);
    assert_eq!(typed_text("bell\u{7}"), None);
    assert_eq!(typed_text(&"a".repeat(MAX_TYPED_CHARS + 1)), None);
}
