use std::sync::{Arc, Mutex, PoisonError};

use app_system_base::{
    Code,
    contract::{Caller, Failure},
    oneshot,
};
use fuyu_system_input::keyboard::{KeyTap, Keyboard, Modifier, ParsedKey, TypeText};

use super::*;

#[derive(Clone, Default)]
struct Fake {
    window: Option<Window>,
    after: Option<(&'static str, Option<Window>)>,
    refused: bool,
    password: bool,
    password_after: Option<&'static str>,
    locked_after: Option<&'static str>,
    unsupported_key: Option<ParsedKey>,
    done: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn facing(window: Window) -> Self {
        Self {
            window: Some(window),
            ..Self::default()
        }
    }

    fn note(&self, what: impl Into<String>) {
        self.done
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(what.into());
    }

    fn done(&self) -> Vec<String> {
        self.done
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Desk for Fake {
    fn front(&self) -> Option<Window> {
        let done = self.done();
        self.after
            .filter(|(step, _)| done.iter().any(|one| one == step))
            .map_or(self.window, |(_, window)| window)
    }

    fn type_piece(&self, piece: &str) -> bool {
        self.note(format!("type {piece}"));
        true
    }

    fn tap(&self, key: ParsedKey, modifiers: &[Modifier]) -> Result<()> {
        if self.unsupported_key == Some(key) {
            return Err(Error::unsupported("unsupported key on this system"));
        }
        self.note(format!("tap {key:?} {modifiers:?}"));
        Ok(())
    }

    fn is_password(&self, _window: Window) -> bool {
        self.password
            || self
                .password_after
                .is_some_and(|step| self.done().iter().any(|one| one == step))
    }

    fn let_go(&self) {
        self.note("let go");
    }

    fn may_send_keys(&self) -> bool {
        !self.refused
    }

    fn unlocked(&self) -> bool {
        !self
            .locked_after
            .is_some_and(|step| self.done().iter().any(|one| one == step))
    }

    fn pause(&self, duration: Duration) {
        self.note(format!("wait {}", duration.as_millis()));
    }
}

#[test]
fn typing_chunks_characters_and_optionally_presses_enter() {
    let short = Fake::facing(Window::default());
    assert!(Typer::new(short.clone()).type_text("你好", false).is_ok());
    assert_eq!(short.done(), ["wait 70", "let go", "type 你好"]);

    let long_remote = Fake::facing(Window {
        remote: true,
        ..Window::default()
    });
    assert!(
        Typer::new(long_remote.clone())
            .type_text("0123456789abcdef", true)
            .is_ok()
    );
    assert_eq!(
        long_remote.done(),
        [
            "wait 350",
            "let go",
            "type 0123456789",
            "wait 4",
            "type abcdef",
            "wait 70",
            "tap Enter []",
        ]
    );
}

#[test]
fn password_fields_secret_apps_and_elevated_windows_are_refused() {
    let password_box = Fake {
        password: true,
        ..Fake::facing(Window::default())
    };
    let secret_app = Fake::facing(Window {
        secret: true,
        ..Window::default()
    });
    let elevated = Fake::facing(Window {
        elevated: true,
        ..Window::default()
    });
    for desk in [password_box, secret_app, elevated] {
        assert_eq!(
            Typer::new(desk.clone())
                .type_text("secret", true)
                .unwrap_err()
                .code,
            Code::Protected
        );
        assert_eq!(
            Typer::new(desk.clone())
                .key_tap(ParsedKey::Letter(b'A'), &[Modifier::Ctrl])
                .unwrap_err()
                .code,
            Code::Protected
        );
        assert!(!desk.done().iter().any(|step| step.starts_with("type ") || step.starts_with("tap ")));
    }
}

#[test]
fn focus_moving_to_another_window_or_password_field_stops_remaining_keys() {
    let other = Window {
        id: 2,
        ..Window::default()
    };
    let moved = Fake {
        after: Some(("type 0123456789", Some(other))),
        ..Fake::facing(Window {
            id: 1,
            ..Window::default()
        })
    };
    assert_eq!(
        Typer::new(moved.clone())
            .type_text("0123456789abcdef", true)
            .unwrap_err()
            .code,
        Code::Gone
    );
    assert_eq!(
        moved.done(),
        ["wait 70", "let go", "type 0123456789", "wait 4"]
    );

    let entered_password = Fake {
        password_after: Some("type hello"),
        ..Fake::facing(Window::default())
    };
    assert_eq!(
        Typer::new(entered_password.clone())
            .type_text("hello", true)
            .unwrap_err()
            .code,
        Code::Protected
    );
    assert_eq!(
        entered_password.done(),
        ["wait 70", "let go", "type hello", "wait 70"]
    );
}

#[test]
fn missing_permission_and_locked_screen_fail_with_distinct_codes() {
    let unpermitted = Fake {
        refused: true,
        ..Fake::facing(Window::default())
    };
    let error = Typer::new(unpermitted).type_text("hi", false).unwrap_err();
    assert_eq!(error.code, Code::OsPermission);
    assert_eq!(error.permission.as_deref(), Some("accessibility"));

    let locked = Fake {
        locked_after: Some("wait 70"),
        ..Fake::facing(Window::default())
    };
    assert_eq!(
        Typer::new(locked).type_text("hi", false).unwrap_err().code,
        Code::Gone
    );
}

fn service(desk: &Fake, left: bool) -> KeyboardService<Fake> {
    let noted = desk.clone();
    KeyboardService {
        typer: Arc::new(Typer::new(desk.clone())),
        leave: Arc::new(move |plugin, _| {
            noted.note(format!("leave {plugin}"));
            Box::pin(async move { left })
        }),
    }
}

fn caller(by_user: bool) -> Caller {
    Caller::of(&Arc::from("@a/voice")).with_by_user(by_user)
}

#[test]
fn service_requires_by_user_validates_before_leaving_and_works_without_an_open_popup() {
    let desk = Fake::facing(Window::default());
    let svc = service(&desk, false);
    assert!(
        oneshot::wait(svc.type_text(caller(false), TypeText::new("hi")))
            .unwrap_err()
            .is(Failure::UNSUPPORTED)
    );
    assert!(
        oneshot::wait(svc.key_tap(caller(false), KeyTap::new("Escape")))
            .unwrap_err()
            .is(Failure::UNSUPPORTED)
    );
    assert!(
        oneshot::wait(svc.type_text(caller(true), TypeText::new("")))
            .unwrap_err()
            .is(Failure::BAD_PARAMS)
    );
    assert!(
        oneshot::wait(svc.key_tap(caller(true), KeyTap::new("Bogus")))
            .unwrap_err()
            .is(Failure::BAD_PARAMS)
    );
    assert!(desk.done().is_empty());

    assert_eq!(
        oneshot::wait(svc.key_tap(
            caller(true),
            KeyTap::new("v").with_modifiers(vec![Modifier::Shift, Modifier::Ctrl, Modifier::Ctrl])
        )),
        Ok(())
    );
    assert_eq!(
        desk.done(),
        ["leave @a/voice", "wait 70", "let go", "tap Letter(86) [Ctrl, Shift]"]
    );
}
