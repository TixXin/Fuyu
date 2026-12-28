use std::{
    sync::{Mutex, PoisonError},
    thread,
};

use app_system_base::{contract::Caller, oneshot};
use fuyu_system_input::selection::Selections as Contract;

use super::{port::Before, *};

#[derive(Default)]
struct Board {
    text: String,
    version: u64,
    keys: Vec<CopyKeys>,
    can_save: bool,
}

struct Port {
    board: Arc<Mutex<Board>>,
}

fn lock(board: &Mutex<Board>) -> std::sync::MutexGuard<'_, Board> {
    board.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ClipboardPort for Port {
    type Saved = String;

    fn snapshot(&mut self) -> Option<String> {
        let board = lock(&self.board);
        board.can_save.then(|| board.text.clone())
    }

    fn text(&mut self) -> Option<String> {
        Some(lock(&self.board).text.clone())
    }

    fn put_back(&mut self, saved: &String) -> Result<(), String> {
        let mut board = lock(&self.board);
        board.text = saved.clone();
        board.version += 1;
        Ok(())
    }

    fn version(&mut self) -> Option<u64> {
        Some(lock(&self.board).version)
    }

    fn before(&mut self) -> Before<String> {
        Before {
            original: self.text(),
            private: false,
            saved: self.snapshot(),
            version: self.version(),
        }
    }
}

struct Fake {
    board: Arc<Mutex<Board>>,
    path: &'static str,
    seen: Accessible,
    reach: Reach,
    selected: Option<&'static str>,
    may_send_keys: bool,
}

impl Fake {
    fn new(selected: Option<&'static str>) -> Self {
        let board = Board {
            text: "kept".into(),
            can_save: true,
            ..Board::default()
        };
        Self {
            board: Arc::new(Mutex::new(board)),
            path: r"C:\Apps\Editor.exe",
            seen: Accessible::Missing,
            reach: Reach::Open,
            selected,
            may_send_keys: true,
        }
    }
}

impl Desk for Fake {
    type Clipboard = Port;

    fn front(&self) -> Front {
        Front {
            window: 1,
            process: 7,
        }
    }

    fn program(&self, _: Front) -> Program {
        Program {
            path: self.path.into(),
            class: String::new(),
        }
    }

    fn reach(&self, _: Front) -> Reach {
        self.reach
    }

    fn accessible(&self) -> Accessible {
        self.seen.clone()
    }

    fn clipboard(&self, _: Front, _: bool) -> Port {
        Port {
            board: Arc::clone(&self.board),
        }
    }

    fn may_send_keys(&self) -> bool {
        self.may_send_keys
    }

    fn send_copy(&self, keys: CopyKeys) {
        let mut board = lock(&self.board);
        board.keys.push(keys);
        if let Some(selected) = self.selected {
            board.text = selected.into();
            board.version += 1;
        }
    }
}

fn run(fake: Fake) -> (Selection, String, Vec<CopyKeys>) {
    let board = Arc::clone(&fake.board);
    let got = Selections::new(fake).get();
    for _ in 0..300 {
        if lock(&board).text == "kept" {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let board = lock(&board);
    (got, board.text.clone(), board.keys.clone())
}

#[test]
fn what_accessibility_tells_is_used_without_touching_the_clipboard() {
    let mut fake = Fake::new(Some("copied"));
    fake.seen = Accessible::Text("told".into());
    assert_eq!(run(fake), (Selection::text("told"), "kept".into(), vec![]));
}

#[test]
fn a_password_field_and_a_password_manager_are_left_alone() {
    let mut fake = Fake::new(Some("secret"));
    fake.seen = Accessible::Protected;
    assert_eq!(run(fake), (Selection::Nothing, "kept".into(), vec![]));
    let mut fake = Fake::new(Some("secret"));
    fake.path = r"C:\Apps\KeePass.exe";
    fake.seen = Accessible::Text("secret".into());
    assert_eq!(run(fake), (Selection::Nothing, "kept".into(), vec![]));
}

#[test]
fn a_selection_is_copied_and_the_clipboard_put_back() {
    let got = run(Fake::new(Some("picked")));
    assert_eq!(
        got,
        (
            Selection::text("picked"),
            "kept".into(),
            vec![CopyKeys::Standard]
        )
    );
    let nothing = run(Fake::new(None));
    assert_eq!(nothing.0, Selection::Nothing);
    assert_eq!(nothing.1, "kept");
}

#[test]
fn a_terminal_is_copied_from_only_when_it_cannot_be_read() {
    let mut fake = Fake::new(Some("picked"));
    fake.path = r"C:\Apps\WindowsTerminal.exe";
    fake.seen = Accessible::Empty;
    assert_eq!(run(fake), (Selection::Nothing, "kept".into(), vec![]));
    let mut fake = Fake::new(Some("picked"));
    fake.path = r"C:\Apps\WindowsTerminal.exe";
    assert_eq!(run(fake).2, [CopyKeys::CtrlInsert]);
}

#[test]
fn an_administrator_window_gets_no_keys_and_an_unsure_one_says_so_when_nothing_comes() {
    let mut fake = Fake::new(Some("picked"));
    fake.reach = Reach::Elevated;
    assert_eq!(run(fake), (Selection::Elevated, "kept".into(), vec![]));
    let mut fake = Fake::new(None);
    fake.reach = Reach::Unsure;
    assert_eq!(run(fake).0, Selection::Elevated);
}

#[test]
fn a_mac_that_has_not_allowed_accessibility_says_so_unless_the_text_must_stay_secret() {
    let mut fake = Fake::new(Some("picked"));
    fake.may_send_keys = false;
    assert_eq!(run(fake), (Selection::Unpermitted, "kept".into(), vec![]));
    let mut fake = Fake::new(Some("secret"));
    fake.may_send_keys = false;
    fake.path = r"C:\Apps\KeePass.exe";
    assert_eq!(run(fake), (Selection::Nothing, "kept".into(), vec![]));
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_not_copied_over() {
    let fake = Fake::new(Some("picked"));
    lock(&fake.board).can_save = false;
    assert_eq!(run(fake), (Selection::Unsaved, "kept".into(), vec![]));
}

#[test]
fn a_plugin_is_answered_through_the_service() {
    let mut fake = Fake::new(None);
    fake.seen = Accessible::Text("told".into());
    let service = SelectionsService(Arc::new(Selections::new(fake)));
    let got = oneshot::wait(service.get(Caller::default(), ()));
    assert_eq!(got.ok(), Some(Selection::text("told")));
}

#[test]
fn the_box_around_a_selection_covers_every_line_and_skips_broken_ones() {
    let lines = [10.0, 20.0, 100.0, 12.0, 0.0, 32.0, 50.0, 12.0, 5.0, 5.0, 0.0, 9.0];
    let area = super::enclosing(&lines).unwrap();
    assert_eq!((area.x, area.y, area.width, area.height), (0, 20, 110, 24));
    assert!(super::enclosing(&[f64::NAN, 0.0, 1.0, 1.0]).is_none());
    assert!(super::enclosing(&[]).is_none());
}
