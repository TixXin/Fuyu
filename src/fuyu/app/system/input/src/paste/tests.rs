use std::sync::{Arc, Mutex, PoisonError};

use app_system_base::{
    contract::{Caller, Failure},
    oneshot,
};
use fuyu_system_input::paste::{App, Paste, Pasting};

use super::*;

#[derive(Clone, Default)]
struct Fake {
    window: Option<Window>,
    after: Option<(&'static str, Option<Window>)>,
    refused: bool,
    locked_after: Option<&'static str>,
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

    fn paste(&self) {
        self.note("paste");
    }

    fn enter(&self) {
        self.note("enter");
    }

    fn let_go(&self) {
        self.note("let go");
    }

    fn may_send_keys(&self) -> bool {
        !self.refused
    }

    fn unlocked(&self) -> bool {
        !self.locked_after.is_some_and(|step| self.done().iter().any(|one| one == step))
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
        leave: Arc::new(move |plugin| {
            asked.note(format!("leave {plugin}"));
            Box::pin(async move { comes_back })
        }),
        target: Arc::new(|| {
            Some(App {
                name: "Code".into(),
                file: "Code.exe".into(),
                path: "C:/Code.exe".into(),
                own: false,
            })
        }),
    }
}

fn caller() -> Caller {
    Caller::of(&Arc::from("@a/history"))
}

fn ask(desk: &Fake, comes_back: bool) -> Result<Pasted, Failure> {
    oneshot::wait(service(desk, comes_back).paste(caller(), Paste { enter: false }))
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
}
