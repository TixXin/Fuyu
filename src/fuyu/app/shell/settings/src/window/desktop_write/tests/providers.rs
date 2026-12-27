use app_kernel::Why;

use super::*;
use crate::DesktopSave::{Conflict, Saved as Written, Unchanged};

#[gpui::test]
fn a_reinstall_at_load_or_inside_the_queue_cannot_lend_its_identity(cx: &mut TestAppContext) {
    let host = source();
    let (shown, cx) = open(cx, host.desk.clone(), Lang::Zh);
    for runtime in ["rust", "node"] {
        let before = host.desk.plugin_states();
        let facts = host.desk.facts();
        host.install(runtime, "1.0", true);
        let batch = super::super::load(host.desk.as_ref(), before, &facts);
        cx.update(|window, cx| shown.update(cx, |view, cx| {
            view.facts = facts;
            view.desktop = view.desktop_edits.loaded(batch).0;
            view.change(SECOND, &Value::Flag(false), window, cx);
        }));
        check(cx, &shown, &pair(), Some(Word::NotSaved));
        for (key, value) in [(CLOCKS, false), (OTHER, true), (SECOND, false)] {
            cx.update(|window, cx| {
                shown.update(cx, |view, cx| {
                    view.change(key, &Value::Flag(value), window, cx);
                    if key == OTHER {
                        view.reload(window, cx);
                        view.change("desktop/click_through/3", &Value::Flag(true), window, cx);
                    }
                });
                host.install(runtime, "1.0", true);
            });
            check(cx, &shown, &pair(), Some(Word::NotSaved));
            assert!(host.take().is_empty());
        }
    }
}

#[gpui::test]
fn a_successful_add_does_not_transfer_a_queued_switch_to_a_new_package(cx: &mut TestAppContext) {
    let host = Fixture::new();
    host.install("node", "1.0", true);
    let (shown, cx) = open(cx, host.desk.clone(), Lang::En);
    let (add, switch) = cx.update(|_, cx| shown.update(cx, |view, _| {
        let on = Value::Flag(true);
        let add = view.desktop_write(OTHER, &on).unwrap();
        let switch = view.desktop_write("desktop/click_through/3", &on).unwrap();
        (add, switch)
    }));
    assert_eq!(add(host.desk.as_ref()), Ok(None));
    host.install("node", "1.0", true);
    cx.update(|window, cx| shown.update(cx, |view, cx| view.reload(window, cx)));
    let mut saved = pair();
    saved.cards.add(ID, "other", Home::default(), Frame::default()).unwrap();
    check(cx, &shown, &saved, None);
    assert!(switch(host.desk.as_ref()).is_err());
    assert_eq!(host.desk.desktop().0, saved);
    assert_eq!(host.take(), [saved]);
}

#[gpui::test]
fn rereading_after_a_lock_change_cannot_rebind_the_form(cx: &mut TestAppContext) {
    let host = source();
    let (shown, cx) = open(cx, host.desk.clone(), Lang::En);
    host.install("rust", "1.0", true);
    let mut saved = pair();
    saved.settings.locked = true;
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(LOCK, &Value::Flag(true), window, cx);
    }));
    check(cx, &shown, &saved, None);
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(SECOND, &Value::Flag(false), window, cx);
    }));
    check(cx, &shown, &saved, Some(Word::NotSaved));
    assert_eq!(host.take(), [saved]);
}

#[gpui::test]
fn disabling_allows_recovery_but_uninstall_needs_a_fresh_read(cx: &mut TestAppContext) {
    let host = source();
    let (shown, cx) = open(cx, host.desk.clone(), Lang::En);
    host.runtime.block_on(host.kernel.turn_off(ID, Why::User)).unwrap();
    let mut saved = pair();
    saved.cards.set_click_through("2", false);
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(SECOND, &Value::Flag(false), window, cx);
    }));
    check(cx, &shown, &saved, None);
    host.runtime.block_on(host.kernel.uninstall(ID, true)).unwrap();
    for problem in [Some(Word::NotSaved), None] {
        cx.update(|window, cx| shown.update(cx, |view, cx| {
            view.change("desktop/click_through/1", &Value::Flag(false), window, cx);
        }));
        if problem.is_none() {
            saved.cards.set_click_through("1", false);
        }
        check(cx, &shown, &saved, problem);
    }
}

#[test]
fn absent_providers_allow_only_one_existing_switch_off_without_a_takeover() {
    let host = Fixture::new();
    let desk = host.desk.as_ref();
    let before = pair();
    let mut restore = before.clone();
    restore.cards.set_click_through("2", false);
    let mut moved = restore.clone();
    moved.cards.items[0].frame.left = 444.0;
    let mut removed = before.clone();
    removed.cards.items.clear();
    let mut both = restore.clone();
    both.cards.set_click_through("1", false);
    let mut global = restore.clone();
    global.settings.locked = true;
    let mut added = before.clone();
    added.cards.add(ID, "other", Home::default(), Frame::default()).unwrap();
    for bad in [moved, removed, both, global, added] {
        assert_eq!(desk.set_desktop_widget_from(&before, &bad, None), Ok(Conflict));
    }
    assert!(host.take().is_empty());
    assert_eq!(desk.set_desktop_widget_from(&before, &restore, None), Ok(Written));
    assert_eq!(desk.set_desktop_widget_from(&before, &restore, None), Ok(Unchanged));
    assert_eq!(desk.set_desktop_widget_from(&restore, &before, None), Ok(Conflict));
    host.replace(&before);
    host.install("node", "1.0", true);
    assert_eq!(desk.set_desktop_widget_from(&before, &restore, None), Ok(Conflict));
    assert_eq!(desk.desktop().0, before);
    assert!(host.take().is_empty());
}

#[gpui::test]
fn a_synthesized_number_is_not_proof_even_if_written_before_the_click(cx: &mut TestAppContext) {
    let host = source();
    let mut raw = json!(pair());
    raw["made"] = json!(1);
    raw["items"][1].as_object_mut().unwrap().remove("id");
    host.kept.set("desktop", &raw).unwrap();
    let (shown, cx) = open(cx, host.desk.clone(), Lang::Zh);
    host.replace(&pair());
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(SECOND, &Value::Flag(false), window, cx);
    }));
    check(cx, &shown, &pair(), Some(Word::NotSaved));
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(CLOCKS, &Value::Flag(false), window, cx));
        host.kept.set("desktop", &raw).unwrap();
    });
    check(cx, &shown, &pair(), Some(Word::NotSaved));
    assert_eq!(host.kept.get::<Json>("desktop").unwrap(), Some(raw));
}

#[gpui::test]
fn an_unavailable_roster_keeps_layout_controls_but_rejects_widget_edits(cx: &mut TestAppContext) {
    let told = Arc::new(Told::default());
    lock(&told.facts).widgets.push(offer("tea#card"));
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change("desktop/on", &Value::Flag(true), window, cx);
        view.change("desktop/card/tea#card", &Value::Flag(true), window, cx);
    }));
    let mut saved = Saved::default();
    saved.settings.on = true;
    check(cx, &shown, &saved, Some(Word::NotSaved));
    assert_eq!(told.desktop().0, saved);
}

#[gpui::test]
fn a_write_failure_and_close_never_replay_the_optimistic_layout(cx: &mut TestAppContext) {
    let host = source();
    let (shown, cx) = open(cx, host.desk.clone(), Lang::Zh);
    let path = host.home.path().join("settings.json");
    std::fs::rename(&path, host.home.path().join("before.json")).unwrap();
    std::fs::create_dir(&path).unwrap();
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(SECOND, &Value::Flag(false), window, cx);
    }));
    check(cx, &shown, &pair(), Some(Word::NotSaved));
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| {
            view.change(OTHER, &Value::Flag(true), window, cx);
            view.change("desktop/click_through/3", &Value::Flag(true), window, cx);
        });
        window.remove_window();
    });
    cx.run_until_parked();
    assert_eq!(host.desk.desktop().0, pair());
    assert!(host.take().is_empty());
}
