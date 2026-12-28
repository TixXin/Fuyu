use std::sync::{Arc, Mutex, PoisonError};

use app_system_base::{
    contract::{Caller, Failure},
    oneshot,
};
use fuyu_system_input::paste::{App, Paste, PasteTo, Pasting, SubmitKey, WindowKey};

use super::*;

struct FakeSaved {
    board: Arc<Mutex<String>>,
    previous: String,
    done: Arc<Mutex<Vec<String>>>,
}

impl SavedClipboard for FakeSaved {
    fn restore(self: Box<Self>) {
        *self.board.lock().unwrap_or_else(PoisonError::into_inner) = self.previous;
        self.done
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("restore".into());
    }
}

#[derive(Clone)]
struct Fake {
    window: Arc<Mutex<Option<Window>>>,
    known: Vec<Window>,
    after: Option<(&'static str, Option<Window>)>,
    refused: bool,
    password: bool,
    unsaved: bool,
    focus_refused: bool,
    locked_after: Option<&'static str>,
    board: Arc<Mutex<String>>,
    done: Arc<Mutex<Vec<String>>>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            window: Arc::new(Mutex::new(None)),
            known: Vec::new(),
            after: None,
            refused: false,
            password: false,
            unsaved: false,
            focus_refused: false,
            locked_after: None,
            board: Arc::new(Mutex::new("kept".into())),
            done: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl Fake {
    fn facing(window: Window) -> Self {
        Self {
            window: Arc::new(Mutex::new(Some(window))),
            known: vec![window],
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

    fn board(&self) -> String {
        self.board
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Desk for Fake {
    fn front(&self) -> Option<Window> {
        let done = self.done();
        let current = *self.window.lock().unwrap_or_else(PoisonError::into_inner);
        self.after
            .filter(|(step, _)| done.iter().any(|one| one == step))
            .map_or(current, |(_, window)| window)
    }

    fn window(&self, id: u64) -> Option<Window> {
        self.known
            .iter()
            .copied()
            .find(|window| window.id == id as isize)
    }

    fn focus(&self, id: u64) -> bool {
        self.note(format!("focus {id}"));
        if self.focus_refused {
            return false;
        }
        let Some(found) = self.window(id) else {
            return false;
        };
        *self.window.lock().unwrap_or_else(PoisonError::into_inner) = Some(found);
        true
    }

    fn is_password(&self, _window: Window) -> bool {
        self.password
    }

    fn write_preserving(&self, text: &str) -> Option<Box<dyn SavedClipboard>> {
        if self.unsaved {
            return None;
        }
        let mut board = self.board.lock().unwrap_or_else(PoisonError::into_inner);
        let previous = board.clone();
        *board = text.to_owned();
        drop(board);
        self.note(format!("save+write {text}"));
        Some(Box::new(FakeSaved {
            board: Arc::clone(&self.board),
            previous,
            done: Arc::clone(&self.done),
        }))
    }

    fn write_unrecorded(&self, text: &str) -> bool {
        if self.unsaved {
            return false;
        }
        *self.board.lock().unwrap_or_else(PoisonError::into_inner) = text.to_owned();
        self.note(format!("write {text}"));
        true
    }

    fn paste(&self) {
        self.note("paste");
    }

    fn enter(&self) {
        self.note("enter");
    }

    fn command_enter(&self) {
        self.note("command-enter");
    }

    fn escape(&self) {
        self.note("escape");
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
fn keys_go_out_once_the_window_has_settled() {
    let cases = [
        (false, false, vec!["wait 70", "let go", "paste"]),
        (false, true, vec!["wait 70", "let go", "paste", "wait 70", "enter"]),
        (true, false, vec!["wait 350", "let go", "paste"]),
    ];
    for (remote, enter, expected) in cases {
        let desk = Fake::facing(Window {
            remote,
            ..Window::default()
        });
        assert_eq!(Paster::new(desk.clone()).send(enter), Pasted::Sent);
        assert_eq!(desk.done(), expected);
    }
}

#[test]
fn keys_stay_away_from_a_window_the_user_moved_to() {
    let another = Window {
        id: 2,
        ..Window::default()
    };
    let cases = [
        ("wait 70", Some(another), vec!["wait 70", "let go"]),
        ("let go", Some(another), vec!["wait 70", "let go"]),
        ("let go", None, vec!["wait 70", "let go"]),
        (
            "paste",
            Some(another),
            vec!["wait 70", "let go", "paste", "wait 70"],
        ),
        ("paste", None, vec!["wait 70", "let go", "paste", "wait 70"]),
    ];
    for (step, front, expected) in cases {
        let desk = Fake {
            after: Some((step, front)),
            ..Fake::facing(Window {
                id: 1,
                ..Window::default()
            })
        };
        assert_eq!(Paster::new(desk.clone()).send(true), Pasted::NoTarget);
        assert_eq!(desk.done(), expected);
    }
}

#[test]
fn locking_before_either_keystroke_stops_the_paste() {
    for (step, pasted) in [("wait 70", false), ("let go", false), ("paste", true)] {
        let desk = Fake {
            locked_after: Some(step),
            ..Fake::facing(Window::default())
        };
        assert_eq!(Paster::new(desk.clone()).send(true), Pasted::NoTarget);
        assert_eq!(desk.done().iter().any(|one| one == "paste"), pasted);
        assert!(!desk.done().iter().any(|one| one == "enter"));
    }
}

#[test]
fn nothing_is_pressed_when_the_window_cannot_take_it() {
    let own = Fake::facing(Window {
        own: true,
        ..Window::default()
    });
    let elevated = Fake::facing(Window {
        elevated: true,
        ..Window::default()
    });
    let refused = Fake {
        refused: true,
        ..Fake::facing(Window::default())
    };
    for (desk, expected) in [
        (Fake::default(), Pasted::NoTarget),
        (own, Pasted::NoTarget),
        (elevated, Pasted::Elevated),
        (refused, Pasted::Unpermitted),
    ] {
        assert_eq!(Paster::new(desk.clone()).send(true), expected);
        assert_eq!(desk.done(), Vec::<String>::new());
    }
}

fn service(desk: &Fake, comes_back: bool) -> PasteService<Fake> {
    let asked = desk.clone();
    PasteService {
        paster: Arc::new(Paster::new(desk.clone())),
        leave: Arc::new(move |plugin, by_user| {
            let how = if by_user { " by the user" } else { "" };
            asked.note(format!("leave {plugin}{how}"));
            Box::pin(async move { comes_back })
        }),
        target: Arc::new(|| {
            Some(App::new("Code".into(), "Code.exe".into(), "C:/Code.exe".into(), false))
        }),
    }
}

fn caller() -> Caller {
    Caller::of(&Arc::from("@a/history"))
}

fn user() -> Caller {
    caller().with_by_user(true)
}

fn ask(desk: &Fake, comes_back: bool) -> Result<Pasted, Failure> {
    oneshot::wait(service(desk, comes_back).paste(caller(), Paste::new().with_enter(false)))
}

#[test]
fn asking_for_the_target_leaves_the_pop_up_alone() {
    let desk = Fake::default();
    let app = oneshot::wait(service(&desk, true).target(caller(), ())).ok();
    assert_eq!(app.flatten().map(|app| app.name), Some("Code".to_owned()));
    assert_eq!(desk.done(), Vec::<String>::new());
}

#[test]
fn the_pop_up_is_put_away_before_the_keys() {
    let desk = Fake::facing(Window::default());
    assert_eq!(ask(&desk, true).ok(), Some(Pasted::Sent));
    assert_eq!(desk.done(), ["leave @a/history", "wait 70", "let go", "paste"]);
    let stuck = Fake::facing(Window::default());
    assert_eq!(ask(&stuck, false).ok(), Some(Pasted::NoTarget));
    assert_eq!(stuck.done(), ["leave @a/history"]);
    let pressed = Fake::facing(Window::default());
    let pasted = oneshot::wait(service(&pressed, false).paste(user(), Paste::new()));
    assert_eq!(pasted.ok(), Some(Pasted::NoTarget));
    assert_eq!(pressed.done(), ["leave @a/history by the user"]);
}

#[test]
fn targeted_paste_focuses_window_preserves_clipboard_and_sends_submit_key() {
    let other = Window {
        id: 1,
        ..Window::default()
    };
    let claude = Window {
        id: 42,
        ..Window::default()
    };
    let desk = Fake {
        known: vec![other, claude],
        ..Fake::facing(other)
    };
    let request = PasteTo::new(42, "ship it").with_submit(SubmitKey::CommandEnter);
    assert_eq!(Paster::new(desk.clone()).paste_to(&request), Pasted::Sent);
    assert_eq!(
        desk.done(),
        [
            "focus 42",
            "wait 70",
            "let go",
            "save+write ship it",
            "paste",
            "wait 250",
            "command-enter",
            "restore",
        ]
    );
    assert_eq!(desk.board(), "kept");

    let unpreserved = PasteTo::new(42, "keep me")
        .with_submit(SubmitKey::Enter)
        .with_preserve_clipboard(false);
    let desk = Fake::facing(claude);
    assert_eq!(
        Paster::new(desk.clone()).paste_to(&unpreserved),
        Pasted::Sent
    );
    assert_eq!(
        desk.done(),
        ["wait 70", "let go", "write keep me", "paste", "wait 250", "enter"]
    );
    assert_eq!(desk.board(), "keep me");
}

#[test]
fn targeted_paste_restores_clipboard_and_skips_submit_on_focus_loss_or_lock() {
    let target = Window {
        id: 42,
        ..Window::default()
    };
    let other = Window {
        id: 99,
        ..Window::default()
    };
    let moved = Fake {
        after: Some(("paste", Some(other))),
        ..Fake::facing(target)
    };
    assert_eq!(
        Paster::new(moved.clone())
            .paste_to(&PasteTo::new(42, "draft").with_submit(SubmitKey::CommandEnter)),
        Pasted::NoTarget
    );
    assert_eq!(
        moved.done(),
        [
            "wait 70",
            "let go",
            "save+write draft",
            "paste",
            "wait 250",
            "restore",
        ]
    );
    assert_eq!(moved.board(), "kept");

    let locked = Fake {
        locked_after: Some("save+write draft"),
        ..Fake::facing(target)
    };
    assert_eq!(
        Paster::new(locked.clone())
            .paste_to(&PasteTo::new(42, "draft").with_submit(SubmitKey::Enter)),
        Pasted::NoTarget
    );
    assert_eq!(
        locked.done(),
        ["wait 70", "let go", "save+write draft", "restore"]
    );
    assert_eq!(locked.board(), "kept");

    let unsaved = Fake {
        unsaved: true,
        ..Fake::facing(target)
    };
    assert_eq!(
        Paster::new(unsaved.clone()).paste_to(&PasteTo::new(42, "draft")),
        Pasted::Unsaved
    );
    assert_eq!(unsaved.board(), "kept");
}

#[test]
fn window_escape_focuses_target_and_respects_password_and_user_guards() {
    let other = Window {
        id: 1,
        ..Window::default()
    };
    let terminal = Window {
        id: 77,
        ..Window::default()
    };
    let desk = Fake {
        known: vec![other, terminal],
        ..Fake::facing(other)
    };
    let svc = service(&desk, false);
    assert!(
        oneshot::wait(svc.send_key(caller(), WindowKey::new(77)))
            .unwrap_err()
            .is(Failure::UNSUPPORTED)
    );
    assert!(
        oneshot::wait(svc.paste_to(caller(), PasteTo::new(77, "hi")))
            .unwrap_err()
            .is(Failure::UNSUPPORTED)
    );
    assert!(
        oneshot::wait(svc.paste_to(user(), PasteTo::new(77, "")))
            .unwrap_err()
            .is(Failure::BAD_PARAMS)
    );
    assert!(desk.done().is_empty());

    assert_eq!(
        oneshot::wait(svc.send_key(user(), WindowKey::new(77))),
        Ok(Pasted::Sent)
    );
    assert_eq!(
        desk.done(),
        ["leave @a/history by the user", "focus 77", "wait 70", "let go", "escape"]
    );
}
