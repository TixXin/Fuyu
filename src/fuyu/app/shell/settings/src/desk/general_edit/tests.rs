use std::sync::{Barrier, mpsc};

use app_kernel::Preferences;
use app_shell_core::settings::Language::{self, Chinese, English, System};
use serde_json::{Value, json};

use crate::{
    Desk,
    GeneralSave::{Changed, Failed, Saved, Unread},
    Source,
};

fn setup() -> (tempfile::TempDir, Preferences, Desk, mpsc::Receiver<String>) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| send.send(part.to_owned()).unwrap());
    let desk = Desk::new(kept.clone());
    (home, kept, desk, heard)
}

#[test]
fn missing_values_are_defaults_and_only_real_changes_notify() {
    let (home, kept, desk, heard) = setup();
    let source: &dyn Source = &desk;
    assert_eq!(source.set_language_from(Chinese, System), Changed(System));
    assert_eq!(source.set_island_shown_from(false, true), Changed(true));
    assert_eq!(kept.get::<Value>("language").unwrap(), None);
    assert_eq!(kept.get::<Value>("island_off").unwrap(), None);
    assert!(!home.path().join("settings.json").exists());

    assert_eq!(source.set_language_from(System, English), Saved);
    assert_eq!(source.set_island_shown_from(true, false), Saved);
    assert_eq!(source.set_language_from(System, Chinese), Changed(English));
    assert_eq!(source.set_language_from(System, English), Changed(English));
    assert_eq!(source.set_island_shown_from(true, false), Changed(false));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["language", "island_off"]);
    let disk = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(disk.get::<String>("language").unwrap().as_deref(), Some("english"));
    assert_eq!(disk.get::<bool>("island_off").unwrap(), Some(true));

    assert_eq!(source.set_language_from(English, System), Saved);
    assert_eq!(source.set_island_shown_from(false, true), Saved);
    assert_eq!(kept.get::<bool>("island_off").unwrap(), Some(false));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["language", "island_off"]);
}

#[test]
fn two_editors_with_the_same_original_cannot_both_win_or_erase_another_key() {
    let (_home, kept, desk, heard) = setup();
    let other = Desk::new(kept.clone());
    let extra = json!({"future": [true, null, 3]});
    let start = Barrier::new(3);
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            start.wait();
            desk.set_language_from(System, English)
        });
        let second = scope.spawn(|| {
            start.wait();
            other.set_language_from(System, Chinese)
        });
        start.wait();
        kept.set("other", &extra).unwrap();
        (first.join().unwrap(), second.join().unwrap())
    });
    let winner = match (first, second) {
        (Saved, Changed(English)) => English,
        (Changed(Chinese), Saved) => Chinese,
        other => panic!("unexpected language results: {other:?}"),
    };
    assert_eq!(kept.get::<Language>("language").unwrap(), Some(winner));
    let mut parts = heard.try_iter().collect::<Vec<_>>();
    parts.sort();
    assert_eq!(parts, ["language", "other"]);
    assert_eq!(kept.get::<Value>("other").unwrap(), Some(extra));
}

#[test]
fn malformed_values_and_object_forms_of_unit_variants_are_left_intact() {
    let (_home, kept, desk, heard) = setup();
    for bad in [Value::Null, json!({"system":null}), json!([]), json!("future"), json!(1)] {
        kept.set("language", &bad).unwrap();
        kept.set("island_off", &bad).unwrap();
        assert_eq!(desk.set_language_from(System, Chinese), Unread);
        assert_eq!(desk.set_island_shown_from(true, false), Unread);
        for key in ["language", "island_off"] {
            assert_eq!(kept.get::<Value>(key).unwrap().as_ref(), Some(&bad));
        }
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["language", "island_off"]);
    }
}

#[test]
fn a_failed_commit_reads_back_the_previous_values_and_does_not_notify() {
    let (home, kept, desk, heard) = setup();
    std::fs::create_dir(home.path().join("settings.json")).unwrap();
    assert_eq!(desk.set_language_from(System, English), Failed(Some(System)));
    assert_eq!(desk.set_island_shown_from(true, false), Failed(Some(true)));
    assert_eq!(kept.get::<Value>("language").unwrap(), None);
    assert_eq!(kept.get::<Value>("island_off").unwrap(), None);
    assert!(heard.try_recv().is_err());
}
