use app_system_base::Code;

use super::{
    Desk, System,
    forward::{Reach, bring_forward},
};

#[derive(Default)]
struct Fake {
    trusted: bool,
    exposed: Option<bool>,
    activates: bool,
    did: Vec<&'static str>,
}

impl Reach for Fake {
    fn trusted(&mut self) -> bool {
        self.trusted
    }

    fn raise(&mut self) -> Option<bool> {
        self.did.push("raise");
        self.exposed
    }

    fn activate(&mut self) -> bool {
        self.did.push("activate");
        self.activates
    }
}

#[test]
fn without_accessibility_the_program_still_comes_forward() {
    let mut fake = Fake {
        activates: true,
        ..Fake::default()
    };
    bring_forward(&mut fake).unwrap();
    assert_eq!(fake.did, ["activate"]);

    let error = bring_forward(&mut Fake::default()).unwrap_err();
    assert_eq!(error.code, Code::OsPermission);
}

#[test]
fn a_window_that_is_not_exposed_is_reached_through_its_program() {
    let trusted = || Fake {
        trusted: true,
        activates: true,
        ..Fake::default()
    };
    let mut unexposed = trusted();
    bring_forward(&mut unexposed).unwrap();
    assert_eq!(unexposed.did, ["raise", "activate"]);

    let mut exposed = Fake {
        exposed: Some(true),
        ..trusted()
    };
    bring_forward(&mut exposed).unwrap();
    assert_eq!(exposed.did, ["raise", "activate"]);

    let mut refused = Fake {
        trusted: true,
        ..Fake::default()
    };
    assert_eq!(
        bring_forward(&mut refused).unwrap_err().code,
        Code::Failed
    );
}

#[test]
fn flashing_watch_is_unsupported_on_macos() {
    let error = System
        .watch_flashes(Box::new(|_| {}))
        .err()
        .expect("unsupported on macOS");
    assert_eq!(error.code, Code::Unsupported);
}

#[test]
fn focusing_window_zero_is_gone() {
    let error = System.focus(0).unwrap_err();
    assert_eq!(error.code, Code::Gone);
}

#[test]
#[ignore = "reads live macOS window list"]
fn windows_on_screen_can_be_listed() {
    let windows = System.list().unwrap();
    assert!(windows.iter().all(|w| !w.minimized && !w.maximized));
    let _ = System.front();
}
