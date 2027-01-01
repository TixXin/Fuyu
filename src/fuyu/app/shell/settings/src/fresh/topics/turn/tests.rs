use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::Lang;
use gpui::{Role, TestAppContext};
use serde_json::{Value, json};

use super::{FIELDS, TurnField, TurnReceipt};
use crate::{
    Desk, SHORTCUTS, SettingsLayout, Source, Target,
    fresh::{known::Known, pages::{GESTURES, Index}},
    tests::screen::{has, open_on, press, wait},
};

const UNDO: &str = if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" };

fn open(raw: Value) -> (tempfile::TempDir, Arc<Desk>, Preferences) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    kept.set("island", &raw).unwrap();
    (folder, Arc::new(Desk::new(kept.clone())), kept)
}

fn target(field: TurnField) -> Target {
    Target::Field { page: SHORTCUTS, plugin: None, key: field.key().to_owned() }
}

#[test]
fn sidebar_locates_each_switch_without_offering_a_batch_write() {
    let (_folder, desk, _) = open(json!({"arrows":false,"swipe":false}));
    let mut known = Known::read(&*desk);
    for lang in [Lang::Zh, Lang::En] {
        let (index, changes) = Index::read(&known, lang, &SettingsLayout::default(), &Default::default());
        for field in FIELDS {
            let key = field.key();
            let id = format!("{GESTURES}|{key}");
            assert!(changes.iter().flat_map(|group| &group.items).any(|item| item.id == id));
            assert_eq!(index.target(&id), Some(key));
            assert!(Index::on_page_only(&id));
            assert!(!index.can_restore(&id));
            assert!(index.usual(&id).is_empty());
            assert!(known.keep(key, &app_kit::form::Value::Flag(true)).is_none());
        }
    }
}

#[gpui::test]
fn reset_clears_the_explicit_default_and_manual_selection_stores_it(cx: &mut TestAppContext) {
    let (_folder, desk, kept) = open(json!({"swipe":true,"layout":{"extra":1}}));
    let (_view, cx) = open_on(cx, desk.clone(), target(TurnField::Swipe), 1380.);
    let raw = || kept.get::<Value>("island").unwrap().unwrap();
    let reset = "Reset Swipe sideways to turn pages";
    press(cx, Role::Button, reset);
    wait(cx);
    assert_eq!(raw(), json!({"layout":{"extra":1}}));
    assert!(!has(cx, reset));
    cx.simulate_keystrokes(UNDO);
    wait(cx);
    assert_eq!(raw(), json!({"swipe":true,"layout":{"extra":1}}));
    for on in [false, true] {
        press(cx, Role::Switch, "Page arrows beside the panel");
        wait(cx);
        assert_eq!(raw().get("arrows"), Some(&Value::Bool(on)));
    }
    assert!(has(cx, "Reset Page arrows beside the panel"));
    cx.simulate_keystrokes(UNDO);
    wait(cx);
    assert_eq!(raw()["arrows"], false);
    cx.simulate_keystrokes(UNDO);
    wait(cx);
    assert!(raw().get("arrows").is_none());
}

#[gpui::test]
fn no_history_while_pending_and_undo_never_overwrites_an_external_edit(cx: &mut TestAppContext) {
    let (_folder, desk, kept) = open(json!({}));
    let log = desk.save_issues().unwrap();
    let (view, cx) = open_on(cx, desk, target(TurnField::Arrows), 1380.);
    let (send, wait_for_release) = futures::channel::oneshot::channel();
    view.update(cx, |view, cx| {
        use futures::FutureExt;
        view.writing = cx.spawn(async move |_, _| wait_for_release.await.unwrap()).shared();
    });
    press(cx, Role::Switch, "Page arrows beside the panel");
    assert!(!view.read_with(cx, |view, _| view.has_topic_undo()));
    assert_eq!(log.view().entries[0].id.turn_receipt(), None);
    cx.simulate_keystrokes("space");
    assert_eq!(log.view().entries.len(), 1);
    send.send(()).unwrap();
    wait(cx);
    assert_eq!(log.view().entries[0].id.turn_receipt(), Some(TurnReceipt::Written));
    assert!(view.read_with(cx, |view, _| view.has_topic_undo()));
    kept.set("island", &json!({"arrows":true})).unwrap();
    cx.simulate_keystrokes(UNDO);
    wait(cx);
    assert_eq!(log.view().entries.last().unwrap().id.turn_receipt(), Some(TurnReceipt::Rejected));
    assert_eq!(kept.get::<Value>("island").unwrap().unwrap(), json!({"arrows":true}));
}
