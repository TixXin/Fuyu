use std::{fs, sync::Arc};

use app_kernel::KeyError;
use app_kit::{Lang, Spec, Theme, form::{Form, FormEvent, FormListening, FormReset, Value}, install};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use serde_json::json;

use super::{SettingsWindow, commands};
use crate::{
    Target, island_keys, pages::{CHANGED, OVERVIEW, SHORTCUTS},
    tests::{lock, source::{Told, facts}},
};

mod fixture;
use fixture::{COMMANDS, Fixture, NODE, OPEN, RUST, USUAL, button, key, pause, press, settle, turn};

fn listen(cx: &mut VisualTestContext, from: &str) {
    let name = format!("Open, {from}");
    for _ in 0..20 {
        press(cx, &name);
        if button(cx, &name).is_none() {
            return;
        }
    }
    panic!("{name} 一直没开始录");
}

fn record(cx: &mut VisualTestContext, from: &str, input: &'static str) {
    listen(cx, from);
    key(cx, input);
}

fn shown(view: &Entity<SettingsWindow>, cx: &VisualTestContext, plugin: &str, id: &str, expected: &str) {
    view.read_with(cx, |view, cx| {
        assert_eq!(view.form.read(cx).value(&commands::key(plugin, id)), Some(Value::Text(expected.to_owned().into())));
    });
}

fn problem(view: &Entity<SettingsWindow>, cx: &VisualTestContext, why: &str) {
    view.read_with(cx, |view, _| {
        assert!(view.problem.as_ref().is_some_and(|s| s.contains(why)), "{:?}", view.problem);
    });
}

#[gpui::test]
async fn typing_the_default_disabling_and_restoring_are_three_choices(cx: &mut TestAppContext) {
    for id in [RUST, NODE] {
        let fixture = Fixture::new(cx);
        fixture.install(id, COMMANDS);
        let (view, cx) = fixture.open(cx);
        settle(&view, cx).await;
        fixture.check(id, OPEN, None);
        assert!(button(cx, "Reset Open").is_none());
        record(cx, USUAL, "f7");
        settle(&view, cx).await;
        fixture.check(id, OPEN, Some("F7"));
        record(cx, "F7", if cfg!(target_os = "macos") { "f6" } else { "f5" });
        settle(&view, cx).await;
        fixture.check(id, OPEN, Some(USUAL));
        assert!(button(cx, "Reset Open").is_some());
        turn(&view, cx, CHANGED);
        shown(&view, cx, id, OPEN, USUAL);
        press(cx, "Clear Open");
        settle(&view, cx).await;
        fixture.check(id, OPEN, Some(""));
        shown(&view, cx, id, OPEN, "");
        press(cx, "Reset Open");
        settle(&view, cx).await;
        fixture.check(id, OPEN, None);
        assert!(view.read_with(cx, |view, _| view.changed_sections().is_empty()));

        turn(&view, cx, SHORTCUTS);
        shown(&view, cx, id, OPEN, USUAL);
        press(cx, "List, Not set");
        key(cx, "f9");
        settle(&view, cx).await;
        fixture.check(id, "list", Some("F9"));
        press(cx, "List, F9");
        key(cx, "backspace");
        settle(&view, cx).await;
        fixture.check(id, "list", Some(""));
        turn(&view, cx, CHANGED);
        shown(&view, cx, id, "list", "");
        press(cx, "Reset List");
        settle(&view, cx).await;
        fixture.check(id, "list", None);
        assert!(view.read_with(cx, |view, _| view.changed_sections().is_empty()));
        cx.update(|window, _| window.remove_window());
    }
}

#[gpui::test]
async fn changed_keeps_equal_field_table_and_command_resets_together(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let fields = r#"
settings = [
  { key = "sound", kind = "toggle", default = true, title = { zh = "声音", en = "Sound" } },
  { key = "items", kind = "list", id_key = "id", title = { zh = "项目", en = "Items" },
    default = [{ id = "a", name = "A" }], item_fields = [
      { key = "id", kind = "text", title = { zh = "编号", en = "ID" } },
      { key = "name", kind = "text", title = { zh = "名称", en = "Name" } }
    ] }
]
"#;
    fixture.install(NODE, &format!("{COMMANDS}{fields}"));
    fixture.kernel.set(NODE, "sound", Some(json!(true))).unwrap();
    fixture.kernel.set(NODE, "items", Some(json!([{"id":"a","name":"A"}]))).unwrap();
    fixture.kernel.set_key(NODE, OPEN, Some(USUAL)).unwrap();
    fixture.kernel.set_key(NODE, "list", Some("")).unwrap();
    let (view, cx) = fixture.open(cx);
    settle(&view, cx).await;
    turn(&view, cx, CHANGED);
    let count = view.read_with(cx, |view, _| {
        view.changed_sections().iter().map(|section| section.fields.len()).sum::<usize>()
    });
    assert_eq!(count, 4);
    for name in ["Reset Open", "Reset Items", "Reset Sound", "Reset List"] {
        press(cx, name);
        settle(&view, cx).await;
        assert!(button(cx, name).is_none());
    }
    let saved = fixture.kernel.settings_snapshot(NODE).await.unwrap();
    assert!(!saved.is_set("sound") && !saved.is_set("items"));
    fixture.check(NODE, OPEN, None);
    fixture.check(NODE, "list", None);
    assert!(view.read_with(cx, |view, _| view.changed_sections().is_empty()));
    cx.update(|window, _| window.remove_window());
}

#[gpui::test]
async fn two_windows_cannot_reverse_a_newer_choice_or_edit_the_other_owner(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.install(RUST, COMMANDS);
    fixture.install(NODE, COMMANDS);
    fixture.kernel.set_key(NODE, OPEN, Some("F3")).unwrap();
    let (first, release, before) = {
        let (first, cx) = fixture.open(cx);
        settle(&first, cx).await;
        let before = first.read_with(cx, |view, _| view.changes);
        let release = pause(&first, cx);
        record(cx, USUAL, "f7");
        fixture.check(RUST, OPEN, None);
        (first, release, before)
    };
    let (second, cx) = fixture.open(cx);
    settle(&second, cx).await;
    record(cx, USUAL, "f8");
    settle(&second, cx).await;
    fixture.check(RUST, OPEN, Some("F8"));
    release.send(()).unwrap();
    settle(&first, cx).await;
    fixture.check(RUST, OPEN, Some("F8"));
    fixture.check(NODE, OPEN, Some("F3"));
    shown(&first, cx, RUST, OPEN, "F8");
    problem(&first, cx, "changed");
    assert_eq!(first.read_with(cx, |view, _| view.changes), before + 1);
    record(cx, "F3", "f7");
    settle(&second, cx).await;
    fixture.check(NODE, OPEN, Some("F7"));
    fixture.check(RUST, OPEN, Some("F8"));
    cx.update(|window, _| window.remove_window());
}

#[gpui::test]
async fn a_reinstall_a_removed_command_and_an_edit_undone_mid_recording_all_expire(cx: &mut TestAppContext) {
    for id in [RUST, NODE] {
        let fixture = Fixture::new(cx);
        fixture.install(id, COMMANDS);
        let (view, cx) = fixture.open(cx);
        settle(&view, cx).await;
        press(cx, &format!("Open, {USUAL}"));
        fixture.kernel.set_key(id, OPEN, Some("F8")).unwrap();
        fixture.kernel.set_key(id, OPEN, None).unwrap();
        key(cx, "f7");
        settle(&view, cx).await;
        fixture.check(id, OPEN, None);
        problem(&view, cx, "changed");
        press(cx, &format!("Open, {USUAL}"));
        fixture.install(id, COMMANDS);
        key(cx, "f7");
        settle(&view, cx).await;
        fixture.check(id, OPEN, None);
        problem(&view, cx, "changed");
        press(cx, &format!("Open, {USUAL}"));
        fixture.install(id, "");
        key(cx, "f7");
        settle(&view, cx).await;
        assert_eq!(fixture.kernel.key_snapshot(id, OPEN), Err(KeyError::Unavailable));
        assert!(view.read_with(cx, |view, cx| view.form.read(cx).value(&commands::key(id, OPEN)).is_none()));
        problem(&view, cx, "verified");
        fixture.install(id, COMMANDS);
        fixture.check(id, OPEN, None);
        cx.update(|window, _| window.remove_window());
    }
}

#[gpui::test]
async fn aliases_conflict_and_builtins_still_reset_to_the_current_default(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.install(NODE, COMMANDS);
    let own = island_keys::commands().remove(0).with_key(Some("Ctrl+Return".into()));
    fixture.kernel.set_own_commands(island_keys::OWNER, vec![own.clone()]);
    let (view, cx) = fixture.open(cx);
    settle(&view, cx).await;
    record(cx, USUAL, "ctrl-enter");
    settle(&view, cx).await;
    fixture.check(NODE, OPEN, None);
    problem(&view, cx, "Another command");
    shown(&view, cx, NODE, OPEN, USUAL);
    press(cx, "Expand or collapse the panel, Ctrl+Return");
    key(cx, "f7");
    settle(&view, cx).await;
    shown(&view, cx, island_keys::OWNER, OPEN, "F7");
    press(cx, "Reset Expand or collapse the panel");
    settle(&view, cx).await;
    fixture.kernel.set_own_commands(island_keys::OWNER, vec![own.with_key(Some("F11".into()))]);
    cx.update(|window, cx| view.update(cx, |view, cx| view.reload(window, cx)));
    settle(&view, cx).await;
    shown(&view, cx, island_keys::OWNER, OPEN, "F11");
    record(cx, USUAL, "ctrl-enter");
    settle(&view, cx).await;
    let raw = if cfg!(target_os = "macos") { "Control+Enter" } else { "Ctrl+Enter" };
    fixture.check(NODE, OPEN, Some(raw));
    cx.update(|window, _| window.remove_window());
}

fn replay(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext, old: &Entity<Form>, plugin: &str) {
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let key = commands::key(plugin, OPEN);
        for on in [true, false] {
            view.listening(old, &FormListening { key: key.clone(), on }, window, cx);
        }
        view.hear(old, &FormEvent::Change { key: key.clone(), value: Value::Text(USUAL.into()) }, window, cx);
        view.reset_command(old, &FormReset { key }, window, cx);
    }));
}

#[gpui::test]
async fn leaving_blurring_and_reloading_discard_old_capture_and_reset_events(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.install(RUST, COMMANDS);
    fixture.kernel.set_key(RUST, OPEN, Some(USUAL)).unwrap();
    let (view, cx) = fixture.open(cx);
    cx.update(|window, _| window.activate_window());
    settle(&view, cx).await;
    let (before, old) = view.read_with(cx, |view, _| (view.changes, view.form.clone()));
    for blur in [false, true] {
        listen(cx, USUAL);
        if blur {
            cx.update(|window, cx| window.focus(&view.read(cx).handle.clone(), cx));
            cx.run_until_parked();
        } else {
            key(cx, "escape");
        }
        old.update(cx, |_, cx| cx.emit(FormEvent::Change {
            key: commands::key(RUST, OPEN), value: Value::Text(USUAL.into()),
        }));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.changes), before);
    }
    listen(cx, USUAL);
    turn(&view, cx, CHANGED);
    replay(&view, cx, &old, RUST);
    turn(&view, cx, OVERVIEW);
    turn(&view, cx, SHORTCUTS);
    replay(&view, cx, &old, RUST);
    let previous = view.read_with(cx, |view, _| view.form.clone());
    listen(cx, USUAL);
    cx.update(|window, cx| view.update(cx, |view, cx| view.reload(window, cx)));
    settle(&view, cx).await;
    replay(&view, cx, &previous, RUST);
    assert_eq!(view.read_with(cx, |view, _| view.changes), before);
    fixture.check(RUST, OPEN, Some(USUAL));
    record(cx, USUAL, "f7");
    settle(&view, cx).await;
    fixture.check(RUST, OPEN, Some("F7"));
    cx.update(|window, _| window.remove_window());
}

#[gpui::test]
async fn no_snapshot_means_no_clear_record_or_legacy_write(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let source = Arc::new(Told::default());
    *lock(&source.facts) = facts();
    let given = source.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        SettingsWindow::new(given, Target::Page(SHORTCUTS), window, cx)
    });
    cx.simulate_resize(size(px(1000.0), px(1000.0)));
    cx.simulate_accessibility_activation();
    settle(&view, cx).await;
    assert!(button(cx, "Clear open").is_none());
    let key = commands::key("first", "open");
    let form = view.read_with(cx, |view, _| view.form.clone());
    let before = view.read_with(cx, |view, _| view.changes);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let made = view.form_with_plugin_views(None);
        let row = made.sections.iter().flat_map(|s| &s.fields).find(|row| row.key == key).unwrap();
        assert!(!row.blocked.is_empty());
        view.change(&key, &Value::Text("F7".into()), window, cx);
        view.hear(&form, &FormEvent::Change { key: key.clone(), value: Value::Text("".into()) }, window, cx);
        view.reset_command(&form, &FormReset { key }, window, cx);
    }));
    settle(&view, cx).await;
    assert_eq!(view.read_with(cx, |view, _| view.changes), before);
    assert!(source.take().is_empty());
}

#[gpui::test]
async fn explicit_equal_events_are_consumed_once_and_never_inferred_from_end(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.install(NODE, COMMANDS);
    let (view, cx) = fixture.open(cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    let send = |cx: &mut VisualTestContext, id, text: &'static str| {
        let form = view.read_with(cx, |view, _| view.form.clone());
        let key = commands::key(NODE, id);
        form.update(cx, |_, cx| {
            cx.emit(FormListening { key: key.clone(), on: true });
            cx.emit(FormListening { key: key.clone(), on: false });
            let change = FormEvent::Change { key, value: Value::Text(text.into()) };
            cx.emit(change.clone());
            cx.emit(change);
        });
    };
    send(cx, OPEN, USUAL);
    settle(&view, cx).await;
    fixture.check(NODE, OPEN, Some(USUAL));
    send(cx, OPEN, USUAL);
    settle(&view, cx).await;
    fixture.check(NODE, OPEN, Some(USUAL));
    send(cx, "list", "");
    settle(&view, cx).await;
    fixture.check(NODE, "list", Some(""));
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 3);
    assert!(button(cx, "Reset Open").is_some() && button(cx, "Reset List").is_some());
    cx.update(|window, _| window.remove_window());
}

#[gpui::test]
async fn failures_are_reported_and_reloaded_without_retry(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.install(RUST, COMMANDS);
    let (view, cx) = fixture.open(cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    let lock = fixture.kernel.prepare_backup().await.unwrap().unwrap();
    record(cx, USUAL, "f7");
    settle(&view, cx).await;
    problem(&view, cx, "busy");
    drop(lock);
    fixture.check(RUST, OPEN, None);
    let path = fixture.home.path().join("engine/keys.json");
    fs::create_dir(&path).unwrap();
    record(cx, USUAL, "f8");
    settle(&view, cx).await;
    problem(&view, cx, "Could not write");
    fs::remove_dir(path).unwrap();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let original = view.command_keys.rows[&commands::key(RUST, OPEN)].clone();
        view.save_command(original, Some("Ctrl++".into()), window, cx);
    }));
    settle(&view, cx).await;
    problem(&view, cx, "invalid");
    fixture.check(RUST, OPEN, None);
    shown(&view, cx, RUST, OPEN, USUAL);
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 3);
    cx.update(|window, _| window.remove_window());
}

#[gpui::test]
async fn a_saved_reply_cannot_confirm_the_same_shortcut_on_a_new_install(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.install(NODE, COMMANDS);
    let (view, cx) = fixture.open(cx);
    settle(&view, cx).await;
    let wait = pause(&view, cx);
    record(cx, USUAL, "f7");
    let writes = view.read_with(cx, |view, _| view.writes.clone());
    assert!(writes.run_next(fixture.desk.as_ref()).await.is_some());
    fixture.check(NODE, OPEN, Some("F7"));
    fixture.install(NODE, COMMANDS);
    fixture.kernel.set_key(NODE, OPEN, Some("F7")).unwrap();
    wait.send(()).unwrap();
    settle(&view, cx).await;
    problem(&view, cx, "changed");
    shown(&view, cx, NODE, OPEN, "F7");
    cx.update(|window, _| window.remove_window());
}

#[gpui::test]
async fn closing_flushes_only_the_original_queued_request(cx: &mut TestAppContext) {
    for replace in [false, true] {
        let fixture = Fixture::new(cx);
        fixture.install(NODE, COMMANDS);
        let (view, cx) = fixture.open(cx);
        settle(&view, cx).await;
        let hold = pause(&view, cx);
        record(cx, USUAL, "f7");
        if replace {
            fixture.install(NODE, COMMANDS);
            fixture.kernel.set_key(NODE, OPEN, Some("F8")).unwrap();
        }
        let close = cx.update(|window, cx| {
            let close = view.update(cx, |view, _| view.rest());
            window.remove_window();
            close
        });
        close.await;
        drop(hold);
        cx.run_until_parked();
        fixture.check(NODE, OPEN, Some(if replace { "F8" } else { "F7" }));
    }
}

#[gpui::test]
async fn a_stale_reset_keeps_the_other_windows_explicit_disable_even_after_undo(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.install(RUST, COMMANDS);
    fixture.kernel.set_key(RUST, OPEN, Some("")).unwrap();
    let (view, cx) = fixture.open(cx);
    settle(&view, cx).await;
    turn(&view, cx, CHANGED);
    fixture.kernel.set_key(RUST, OPEN, Some("F8")).unwrap();
    fixture.kernel.set_key(RUST, OPEN, Some("")).unwrap();
    press(cx, "Reset Open");
    settle(&view, cx).await;
    problem(&view, cx, "changed");
    fixture.check(RUST, OPEN, Some(""));
    shown(&view, cx, RUST, OPEN, "");
    press(cx, "Reset Open");
    settle(&view, cx).await;
    fixture.check(RUST, OPEN, None);
    turn(&view, cx, SHORTCUTS);
    shown(&view, cx, RUST, OPEN, USUAL);
    cx.update(|window, _| window.remove_window());
}

#[gpui::test]
async fn changing_owners_and_leaving_before_a_reply_cannot_adopt_the_wrong_event(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    fixture.install(RUST, COMMANDS);
    fixture.install(NODE, COMMANDS);
    fixture.kernel.set_key(NODE, OPEN, Some("F3")).unwrap();
    let (view, cx) = fixture.open(cx);
    settle(&view, cx).await;
    let (before, form) = view.read_with(cx, |view, _| (view.changes, view.form.clone()));
    press(cx, &format!("Open, {USUAL}"));
    press(cx, "Open, F3");
    form.update(cx, |_, cx| {
        let key = commands::key(RUST, OPEN);
        cx.emit(FormListening { key: key.clone(), on: false });
        cx.emit(FormEvent::Change { key, value: Value::Text(USUAL.into()) });
    });
    let wait = pause(&view, cx);
    key(cx, "f7");
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 1);
    turn(&view, cx, OVERVIEW);
    fixture.kernel.set_key(NODE, OPEN, Some("F8")).unwrap();
    wait.send(()).unwrap();
    settle(&view, cx).await;
    fixture.check(RUST, OPEN, None);
    fixture.check(NODE, OPEN, Some("F8"));
    assert!(view.read_with(cx, |view, _| view.page() == OVERVIEW && view.problem.is_none()));
    turn(&view, cx, SHORTCUTS);
    shown(&view, cx, RUST, OPEN, USUAL);
    shown(&view, cx, NODE, OPEN, "F8");
    cx.update(|window, _| window.remove_window());
}
