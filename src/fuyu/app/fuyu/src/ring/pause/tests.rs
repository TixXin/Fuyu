mod host;

use std::{fs, sync::{Arc, Barrier, Mutex, mpsc}, thread};

use app_kernel::Preferences;
use app_shell_core::arbiter::notices::{Mode, NOTICES};
use app_shell_settings::{Desk, NoticeEdit, NoticeSave, Source};
use app_shell_ui::PauseOutcome::{Conflict, InvalidData, Saved, Unchanged, Unconfirmed};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::{read, save};
use crate::tastes::Tastes;

struct Store {
    home: TempDir,
    tastes: Tastes,
    kept: Preferences,
    desk: Arc<Desk>,
    writes: mpsc::Receiver<String>,
}

impl Store {
    fn new(initial: Option<Value>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let tastes = Tastes::open(home.path().join("settings.json"), futures::channel::mpsc::unbounded().0);
        let kept = tastes.kept();
        if let Some(raw) = initial {
            kept.set(NOTICES, &raw).unwrap();
        }
        let desk = Arc::new(Desk::new(kept.clone()));
        let (send, writes) = mpsc::channel();
        kept.on_change(move |part| send.send(part.to_owned()).unwrap());
        Self { home, tastes, kept, desk, writes }
    }

    fn check(&self, writes: usize, current: Option<bool>) {
        assert_eq!(self.writes.try_iter().collect::<Vec<_>>(), vec![NOTICES; writes]);
        assert_eq!(read(&self.desk), current);
    }

    fn stored(&self) -> Option<Value> {
        self.kept.get(NOTICES).unwrap()
    }

    fn settings_save(&self, wanted: bool) {
        let shown = self.desk.notice_snapshot().unwrap();
        let edit = NoticeEdit { paused: Some(wanted), ..Default::default() };
        assert_eq!(self.desk.edit_notices_from(&shown, &edit), Ok(NoticeSave::Saved));
    }
}

#[test]
fn two_windows_submitting_the_same_choice_write_once_in_either_direction() {
    for original in [false, true] {
        let store = Store::new(Some(json!({"paused": original})));
        let desk = &store.desk;
        let start = Barrier::new(2);
        let wanted = !original;
        let submit = || {
            start.wait();
            save(desk, original, wanted)
        };
        let (first, second) = thread::scope(|scope| {
            let other = scope.spawn(submit);
            (submit(), other.join().unwrap())
        });
        assert!(matches!((first.0, second.0), (Saved, Unchanged) | (Unchanged, Saved)));
        assert_eq!((first.1, second.1), (Some(wanted), Some(wanted)));
        assert_eq!(save(desk, original, wanted), (Unchanged, Some(wanted)));
        store.check(1, Some(wanted));
        assert_eq!(store.stored(), Some(json!({"paused": wanted})));
    }
}

#[test]
fn the_original_bit_guards_even_an_explicit_no_op_and_has_no_revision_history() {
    let store = Store::new(None);
    assert_eq!(save(&store.desk, true, false), (Unchanged, Some(false)));
    store.check(0, Some(false));
    assert!(!store.home.path().join("settings.json").exists());
    store.settings_save(true);
    assert_eq!(save(&store.desk, false, false), (Conflict, Some(true)));
    store.check(1, Some(true));
    store.settings_save(false);
    assert_eq!(save(&store.desk, false, true), (Saved, Some(true)));
    store.check(2, Some(true));
    assert_eq!(store.stored(), Some(json!({"paused": true})));
}

#[test]
fn a_concurrent_mode_change_and_unknown_source_data_survive_the_pause() {
    let mut raw = json!({
        "mode": "line", "quiet_button": true, "pulse": false, "future": {"v": 42},
        "routes": {"rust#chat": {"glow": true}, "node#chat": {"extra": [1, 2]}},
        "wishes": {"order": ["node", "rust"], "sources_off": [["node", "chat"]],
                   "switches": {"rust": {"holds": false, "later": 8}}}
    });
    let store = Store::new(Some(raw.clone()));
    let desk = &store.desk;
    let shown = desk.notice_snapshot().unwrap();
    let start = Barrier::new(2);
    thread::scope(|scope| {
        let bell = scope.spawn(|| {
            start.wait();
            save(desk, false, true)
        });
        start.wait();
        let edit = NoticeEdit { mode: Some(Mode::Panel), ..Default::default() };
        assert_eq!(desk.edit_notices_from(&shown, &edit), Ok(NoticeSave::Saved));
        assert_eq!(bell.join().unwrap(), (Saved, Some(true)));
    });
    raw["mode"] = json!("panel");
    raw["paused"] = json!(true);
    store.check(2, Some(true));
    let bytes = fs::read(store.home.path().join("settings.json")).unwrap();
    let disk: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(disk[NOTICES], raw);
    assert_eq!(store.stored(), Some(raw));
}

#[test]
fn a_reversal_before_verification_is_reported_without_retrying() {
    for original in [false, true] {
        let store = Store::new(Some(json!({"paused": original})));
        let once = Mutex::new(Some(store.kept.clone()));
        store.kept.on_change(move |part| {
            let other = once.lock().unwrap().take();
            if let Some(other) = other {
                assert_eq!(other.get::<Value>(part).unwrap().unwrap()["paused"], !original);
                other.set(part, &json!({"paused": original})).unwrap();
            }
        });
        assert_eq!(save(&store.desk, original, !original), (Conflict, Some(original)));
        store.check(2, Some(original));
        assert_eq!(store.stored(), Some(json!({"paused": original})));
    }
}

#[test]
fn a_bad_parent_or_bad_pause_is_never_defaulted_or_repaired() {
    for raw in [json!(null), json!([]), json!({"paused": null}), json!({"paused": "true"})] {
        let store = Store::new(Some(raw.clone()));
        for wanted in [true, false] {
            assert_eq!(save(&store.desk, !wanted, wanted), (InvalidData, None));
        }
        store.check(0, None);
        assert_eq!(store.stored(), Some(raw));
    }
}

#[test]
fn a_display_warning_cannot_confirm_a_write_from_a_fallback_value() {
    let store = Store::new(Some(json!({"mode": "future", "paused": true})));
    assert_eq!(save(&store.desk, true, false), (Unconfirmed, None));
    store.check(1, None);
    assert_eq!(store.stored(), Some(json!({"mode": "future", "paused": false})));
}
