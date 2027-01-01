use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Spec, Theme};
use gpui::TestAppContext;
use serde_json::json;

use super::*;
use super::feedback::Action;
use crate::NoticeReceipt::{Rejected, Unchanged, Unknown, Written};
use crate::{Desk, NoticeEdit, NoticeSourceEdit, fresh::OpenFresh, pages::{GENERAL, NOTICES}, tests::words};

fn offer(key: &str) -> Offer {
    Offer {
        key: key.into(),
        from: words("时钟", "Clock"),
        title: words("闹铃", "Alarm"),
    }
}

fn change(key: &str, pick: &'static str) -> FormEvent {
    FormEvent::Change { key: key.into(), value: Value::Text(pick.into()) }
}

#[test]
fn duplicate_names_use_only_the_selected_pair_even_after_reordering() {
    let mut snapshot = Snapshot {
        sources: sources::available(vec![
            offer("@north/clock#ring"), offer("@south/clock#ring"),
            offer("@north/clock#ring"), offer("missing"), offer("empty#"),
        ]),
        ..Snapshot::default()
    };
    snapshot.values.set_source("@south/clock", "ring", Some(true));
    let key = "notices/source/@north/clock#ring";
    for (pick, on) in [("off", Some(false)), ("default", None), ("on", Some(true))] {
        let mut fields = sections(&snapshot, Lang::En).pop().unwrap().fields;
        assert_eq!(fields.len(), 4);
        fields.retain(|field| field.key.starts_with(SOURCE));
        assert_eq!(fields.len(), 2);
        let north = fields.iter().find(|field| field.key == key).unwrap();
        assert!(north.title.contains("@north"));
        let south = fields.iter().find(|field| field.key != key).unwrap();
        assert!(south.title.contains("@south"));
        assert_eq!(south.control.value(), Some(Value::Text("on".into())));
        let selection = Setting::from_field(key, &Value::Text(pick.into()), &snapshot).unwrap();
        let pair = ("@north/clock".to_owned(), "ring".to_owned());
        let patch = NoticeSourceEdit { enabled: Some(on), ..NoticeSourceEdit::default() };
        assert_eq!(selection.edit(), NoticeEdit {
            sources: [(pair, patch)].into(),
            ..NoticeEdit::default()
        });
        snapshot.values.set_source("@north/clock", "ring", on);
        snapshot.sources.reverse();
    }
    snapshot.sources.clear();
    assert!(Setting::from_field(key, &Value::Text("off".into()), &snapshot).is_none());
    assert!(sections(&snapshot, Lang::Zh).last().unwrap().fields.is_empty());
}

#[test]
fn a_source_can_have_its_own_style_and_go_back_to_the_default() {
    let mut snapshot = Snapshot { sources: vec![offer("@north/clock#ring")], ..Snapshot::default() };
    let key = "notices/form/@north/clock#ring";
    let pair = ("@north/clock".to_owned(), "ring".to_owned());
    for (pick, mode) in [("flip", Some(Mode::Flip)), ("default", None)] {
        let target = Setting::from_field(key, &Value::Text(pick.into()), &snapshot).unwrap();
        assert_eq!(target.edit(), NoticeEdit {
            sources: [(pair.clone(), NoticeSourceEdit { mode: Some(mode), ..NoticeSourceEdit::default() })].into(),
            ..NoticeEdit::default()
        });
        snapshot.values.routes.entry("@north/clock#ring".into()).or_default().mode = mode;
        assert!(target.matches(&snapshot.values));
        let fields = sections(&snapshot, Lang::Zh).pop().unwrap().fields;
        let shown = fields.iter().find(|field| field.key == key).unwrap();
        assert_eq!(shown.control.value(), Some(Value::Text(pick.into())));
    }
    assert!(Setting::from_field(key, &Value::Text("odd".into()), &snapshot).is_none());
}

#[test]
fn the_bell_stays_off_the_island_until_it_is_switched_on() {
    let snapshot = Snapshot::default();
    let fields = sections(&snapshot, Lang::Zh).remove(0).fields;
    let bell = fields.iter().find(|field| field.key == BELL).unwrap();
    assert_eq!(bell.control.value(), Some(Value::Flag(false)));
    let home = tempfile::tempdir().unwrap();
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let target = Setting::from_field(BELL, &Value::Flag(true), &snapshot).unwrap();
    let change = Change { from: Snapshot::read(&desk).raw.unwrap(), target, undo: false };
    assert_eq!(change.original(), Setting::Bell(false));
    let (result, after) = change.run(&desk);
    assert_eq!(result, Ok(Written(Ok(()))));
    assert!(after.values.quiet_button && !after.values.paused);
}

#[test]
fn panel_time_is_an_independent_integer_and_is_not_sent_when_switching_styles() {
    let mut snapshot = Snapshot::default();
    assert!(Setting::from_field(SECONDS, &Value::Number(5.0), &snapshot).is_none());
    snapshot.values.mode = Mode::Panel;
    let fields = sections(&snapshot, Lang::Zh);
    let seconds = fields.iter().flat_map(|s| &s.fields).find(|f| f.key == SECONDS).unwrap();
    assert_eq!(seconds.control.value(), Some(Value::Number(8.0)));
    for invalid in [2.0, 3.5, 11.0, f64::NAN] {
        assert!(Setting::from_field(SECONDS, &Value::Number(invalid), &snapshot).is_none());
    }
    for seconds in [3, 10] {
        let value = Value::Number(f64::from(seconds));
        assert_eq!(Setting::from_field(SECONDS, &value, &snapshot).unwrap().edit(), NoticeEdit {
            panel_seconds: Some(seconds),
            ..NoticeEdit::default()
        });
    }
    let banner = Setting::from_field(MODE, &Value::Text("banner".into()), &snapshot).unwrap();
    assert_eq!(banner.edit(), NoticeEdit { mode: Some(Mode::Banner), ..NoticeEdit::default() });
}

#[gpui::test]
fn an_island_pause_survives_a_style_edit_and_conflicts_wait_for_a_choice(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set("notices", &json!({"panel_seconds": 6})).unwrap();
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source: source.clone(), kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(NOTICES.into(), window, cx));
    cx.run_until_parked();
    source.toggle_notices().unwrap();
    view.update_in(cx, |view, window, cx| {
        view.reload(cx);
        view.notice_event(&change(MODE, "panel"), window, cx);
        view.notice_event(&change(MODE, "line"), window, cx);
        assert_eq!(view.known.notices.values.mode, Mode::Banner);
    });
    cx.run_until_parked();
    assert_eq!(kept.get::<serde_json::Value>("notices").unwrap().unwrap(),
        json!({"paused": true, "mode": "panel", "panel_seconds": 6}));
    view.update_in(cx, |view, _, cx| {
        assert!(view.rows.iter().any(|key| key == SECONDS));
        assert_eq!(view.form.read(cx).value(PAUSED), Some(Value::Flag(true)));
        assert_eq!(view.known.notices.values.panel_seconds, 6);
    });

    kept.set("notices", &json!({"paused": true, "mode": "banner", "panel_seconds": 6})).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.notice_event(&change(MODE, "line"), window, cx);
        view.go(GENERAL.into(), window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(NOTICES.into(), window, cx));
    cx.run_until_parked();
    assert_eq!(source.notices().0.mode, Mode::Banner);
    view.update_in(cx, |view, window, cx| {
        assert_eq!(view.known.notices.values.mode, Mode::Banner);
        let writes = view.changes;
        view.notice_event(&change(&format!("{RESOLVE}{MODE}"), "apply"), window, cx);
        assert_eq!(view.changes, writes);
        assert!(!view.notices.pending());
        view.decide_notice(&MODE.into(), Action::Apply, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(source.notices().0.mode, Mode::Line);
    assert_eq!(source.notices().0.panel_seconds, 6);
    view.update_in(cx, |view, window, cx| view.decide_notice(&MODE.into(), Action::Undo, window, cx));
    cx.run_until_parked();
    assert_eq!(source.notices().0.mode, Mode::Banner);
    assert!(source.notices().0.paused);
    view.update_in(cx, |view, _, _| assert!(view.notices.undo.is_none()));
}

#[test]
fn only_a_reload_is_available_without_a_readable_snapshot() {
    let snapshot = Snapshot { error: Some("invalid".into()), ..Snapshot::default() };
    let rows = Page::default().sections(&snapshot, Lang::Zh);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].fields.len(), 1);
    assert!(matches!(rows[0].fields[0].control, Control::Button { .. }));
    assert_eq!(rows[0].fields[0].key, RELOAD);
}

#[gpui::test]
fn a_saved_pause_changed_from_the_island_is_not_reported_as_a_failed_save(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source: source.clone(), kept, island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(NOTICES.into(), window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.notice_event(&FormEvent::Change { key: PAUSED.into(), value: Value::Flag(true) }, window, cx);
    });
    cx.run_until_parked();
    assert!(source.notices().0.paused);

    source.toggle_notices().unwrap();
    view.update_in(cx, |view, _, cx| view.reload(cx));
    cx.run_until_parked();
    view.update_in(cx, |view, _, cx| {
        assert!(!view.notices.attempts.contains_key(PAUSED));
        assert_eq!(view.form.read(cx).value(PAUSED), Some(Value::Flag(false)));
    });
}

#[gpui::test]
fn a_failed_pause_survives_navigation_and_only_retries_on_request(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("settings.json");
    let kept = Preferences::open(path.clone()).0;
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source: source.clone(), kept, island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(NOTICES.into(), window, cx));
    cx.run_until_parked();
    std::fs::create_dir(&path).unwrap();
    view.update_in(cx, |view, window, cx| {
        let pause = FormEvent::Change { key: PAUSED.into(), value: Value::Flag(true) };
        view.notice_event(&pause, window, cx);
        view.go(GENERAL.into(), window, cx);
    });
    cx.run_until_parked();
    std::fs::remove_dir(&path).unwrap();
    view.update_in(cx, |view, window, cx| view.go(NOTICES.into(), window, cx));
    cx.run_until_parked();
    assert!(!source.notices().0.paused);
    view.update_in(cx, |view, window, cx| {
        assert_eq!(view.form.read(cx).value(PAUSED), Some(Value::Flag(false)));
        assert_eq!(view.notices.attempts[PAUSED].result, Some(Err(Issue::Reported(Unknown(NoticeSaveError::WriteFailed)))));
        let writes = view.changes;
        view.decide_notice(&PAUSED.into(), Action::Retry, window, cx);
        assert_eq!(view.changes, writes);
        view.decide_notice(&PAUSED.into(), Action::Reload, window, cx);
    });
    cx.run_until_parked();
    assert!(!source.notices().0.paused);
    view.update_in(cx, |view, window, cx| {
        let attempt = &view.notices.attempts[PAUSED];
        assert_eq!(view.notices.choices(PAUSED, attempt, &view.known.notices).1, Some(Action::Apply));
        view.decide_notice(&PAUSED.into(), Action::Apply, window, cx);
    });
    cx.run_until_parked();
    assert!(source.notices().0.paused);
}

#[test]
fn only_a_verified_save_offers_one_undo_and_it_keeps_the_written_origin() {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    let mut page = Page::default();
    let key: SharedString = MODE.into();
    let change = Change {
        from: Arc::new(desk.notice_snapshot().unwrap()),
        target: Setting::Mode(Mode::Panel),
        undo: false,
    };
    for expected in [Written(Ok(())), Unchanged] {
        page.attempts.insert(key.clone(), Attempt { change: change.clone(), result: None, confirmed: false });
        let (result, latest) = change.run(&desk);
        assert_eq!(result, Ok(expected));
        page.finish(&key, result, &latest);
        if expected == Written(Ok(())) {
            let (_, undo) = page.undo.take().unwrap();
            assert_eq!(undo.target.edit(), NoticeEdit { mode: Some(Mode::Banner), ..Default::default() });
            kept.set("notices", &json!({"mode":"line"})).unwrap();
            assert_eq!(undo.run(&desk).0, Err(Issue::Reported(Rejected(NoticeSaveError::Conflict))));
            assert_eq!(desk.notices().0.mode, Mode::Line);
            kept.set("notices", &json!({"mode":"panel"})).unwrap();
        } else {
            assert!(page.undo.is_none());
        }
    }
}

#[test]
fn failed_writes_remain_actionable_after_a_refresh_and_never_claim_success() {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    kept.set("notices", &json!({"mode":"panel"})).unwrap();
    let snapshot = Snapshot::read(&desk);
    let mut page = Page::default();
    let key: SharedString = SECONDS.into();
    let change = Change {
        from: snapshot.raw.clone().unwrap(),
        target: Setting::Seconds(5),
        undo: false,
    };
    for reason in [NoticeSaveError::WriteFailed, NoticeSaveError::Unavailable, NoticeSaveError::InvalidData] {
        page.attempts.insert(key.clone(), Attempt { change: change.clone(), result: None, confirmed: false });
        page.finish(&key, Err(Issue::Reported(Rejected(reason))), &snapshot);
        page.reloaded(&snapshot);
        assert!(page.undo.is_none());
        let action = page.choices(&key, &page.attempts[&key], &snapshot).1;
        assert_eq!(action == Some(Action::Retry), reason != NoticeSaveError::InvalidData);
    }
    kept.set("notices", &json!({"mode":"banner"})).unwrap();
    let latest = Snapshot::read(&desk);
    page.reloaded(&latest);
    assert_eq!(change.run(&desk).0, Err(Issue::Blocked(Word::NoticeDurationFirst)));
    let rows = page.sections(&latest, Lang::En);
    let fields: Vec<_> = rows.iter().flat_map(|s| &s.fields).collect();
    assert!(!fields.iter().any(|f| f.key == SECONDS));
    assert!(fields.iter().any(|f| f.title.contains(Word::NoticeDurationFirst.text(Lang::En))));
    let style = rows.iter().find(|s| s.fields.iter().any(|f| f.key == MODE)).unwrap();
    let result = style.fields.iter().find(|f| f.key == format!("{RESOLVE}{SECONDS}").as_str()).unwrap();
    assert!(result.title.contains(Word::NoticeNotWritten.text(Lang::En)));
    assert!(result.help.contains("5 s") && result.help.contains("8 s"));
    assert!(result.help.contains("default"));
    assert!(page.choices(&key, &page.attempts[&key], &latest).1.is_none());
    assert_eq!(desk.notices().0.panel_seconds, 8);

    kept.set("notices", &json!({"mode":"panel"})).unwrap();
    let second = std::sync::Mutex::new(Some(kept.clone()));
    kept.on_change(move |_| {
        let once = second.lock().unwrap().take();
        if let Some(other) = once {
            other.set("notices", &json!({"mode":"line","panel_seconds":12})).unwrap();
        }
    });
    page.attempts.insert(key.clone(), Attempt { change: change.clone(), result: None, confirmed: false });
    let (result, latest) = change.run(&desk);
    assert_eq!(result, Err(Issue::Reported(Written(Err(NoticeSaveError::Conflict)))));
    page.finish(&key, result, &latest);
    page.reloaded(&latest);
    assert!(page.undo.is_none());
    assert!(page.choices(&key, &page.attempts[&key], &latest).1.is_none());
    let rows = page.sections(&latest, Lang::En);
    let result = rows.iter().flat_map(|s| &s.fields).find(|f| f.key == format!("{RESOLVE}{SECONDS}").as_str()).unwrap();
    assert!(result.help.contains("Saved 5 s") && result.help.contains(Word::NoticeLine.text(Lang::En)));
    assert!(result.help.contains(Word::NoticeSecondsInvalid.text(Lang::En)));
    assert!(!result.help.contains("10 s") && !result.title.contains(Word::NoticeDurationFirst.text(Lang::En)));
}

#[test]
fn two_changes_are_undone_from_the_latest_to_the_first() {
    let home = tempfile::tempdir().unwrap();
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let mut page = Page::default();
    for (key, target) in [(PAUSED, Setting::Paused(true)), (MODE, Setting::Mode(Mode::Panel))] {
        let change = Change { from: Snapshot::read(&desk).raw.unwrap(), target, undo: false };
        let (result, after) = change.run(&desk);
        page.attempts.insert(key.into(), Attempt { change, result: None, confirmed: false });
        page.finish(&key.into(), result, &after);
    }
    for expected in [MODE, PAUSED] {
        let (key, change) = page.undo.clone().unwrap();
        assert_eq!(key, expected);
        let (result, after) = change.run(&desk);
        assert_eq!(result, Ok(Written(Ok(()))));
        page.attempts.insert(key.clone(), Attempt { change, result: None, confirmed: false });
        page.finish(&key, result, &after);
    }
    assert!(page.undo.is_none() && page.older.is_empty());
    assert_eq!(desk.notices().0, Default::default());
}

#[test]
fn a_new_save_leaves_an_older_undo_failure_visible_but_not_retryable() {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set("notices", &json!({"paused":true})).unwrap();
    let desk = Desk::new(kept);
    let before = Snapshot::read(&desk);
    let from = before.raw.clone().unwrap();
    let undo = Change { from: from.clone(), target: Setting::Paused(false), undo: true };
    let mut page = Page { undo: Some((PAUSED.into(), undo.clone())), ..Page::default() };
    page.attempts.insert(PAUSED.into(), Attempt {
        change: undo, result: Some(Err(Issue::Reported(Rejected(NoticeSaveError::WriteFailed)))), confirmed: false,
    });
    assert!(page.choices(PAUSED, &page.attempts[PAUSED], &before).1 == Some(Action::Retry));
    let change = Change { from, target: Setting::Mode(Mode::Panel), undo: false };
    let (result, after) = change.run(&desk);
    page.attempts.insert(MODE.into(), Attempt { change, result: None, confirmed: false });
    page.finish(&MODE.into(), result, &after);
    assert!(page.choices(PAUSED, &page.attempts[PAUSED], &after).1.is_none());
    assert_eq!(page.undo.unwrap().0, MODE);
}

struct TestHost;

impl app_kernel::Runner for TestHost {
    fn available(&self, _: fuyu_api::PluginRuntime) -> bool {
        true
    }

    fn launch(&self, _: app_kernel::Launch, _: Arc<dyn app_kernel::Hears>) -> app_kernel::Launching<'_> {
        panic!("saving notices must not launch plugins")
    }
}

fn install_timer(
    runtime: &tokio::runtime::Runtime,
    kernel: &app_kernel::Kernel,
    home: &std::path::Path,
    id: &str,
    kind: fuyu_api::PluginRuntime,
) {
    let dir = home.join("fixtures").join(id.replace('/', "_")).join(kind.as_str());
    std::fs::create_dir_all(&dir).unwrap();
    let entry = if kind == fuyu_api::PluginRuntime::Node { "plugin.mjs" } else { "plugin.wasm" };
    std::fs::write(dir.join(entry), "").unwrap();
    let manifest = format!(
        "id = \"{id}\"\nruntime = \"{}\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"box\"\ntitle = {{ zh = \"计时器\", en = \"Timer\" }}\nsummary = {{ zh = \"样例\", en = \"Sample\" }}\nstart_if = \"setting:place\"\nsettings = [{{ key = \"place\", kind = \"folder\", title = {{ zh = \"位置\", en = \"Location\" }}, default = \"\" }}]\npoints = [{{ kind = \"island.banner/v2\", id = \"end\", title = {{ zh = \"倒计时结束\", en = \"Countdown finished\" }} }}]\n",
        kind.as_str()
    );
    std::fs::write(dir.join("plugin.toml"), manifest).unwrap();
    runtime.block_on(kernel.install(dir, false, app_kernel::Patience::User)).unwrap();
}

fn desk_with_timers() -> (tempfile::TempDir, tokio::runtime::Runtime, Preferences, Arc<Desk>) {
    let home = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    let kernel = Arc::new(app_kernel::Kernel::new(app_kernel::Options {
        home: home.path().join("engine"),
        runner: Arc::new(TestHost),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: runtime.handle().clone(),
    }));
    desk.ready(kernel.clone());
    install_timer(&runtime, &kernel, home.path(), "@pine/timer", fuyu_api::PluginRuntime::Rust);
    install_timer(&runtime, &kernel, home.path(), "@lake/timer", fuyu_api::PluginRuntime::Node);
    (home, runtime, kept, desk)
}

#[test]
fn only_modified_editable_notice_rows_expose_custom_reset_and_keep_turn_labels() {
    let (_home, _runtime, kept, desk) = desk_with_timers();
    kept.set(
        "notices",
        &json!({
            "paused": true,
            "mode": "panel",
            "panel_seconds": 5,
            "wishes": { "sources_off": [["@pine/timer", "end"]] }
        }),
    )
    .unwrap();
    let snapshot = Snapshot::read(desk.as_ref());
    let mut page = Page::default();
    let groups = page.sections(&snapshot, Lang::En);
    let fields: Vec<_> = groups.iter().flat_map(|section| &section.fields).collect();
    let find = |key: &str| *fields.iter().find(|field| field.key == key).unwrap();

    let paused = find(PAUSED);
    assert!(matches!(paused.control, Control::Toggle(true)));
    assert!(paused.changed());

    for key in [MODE, SECONDS, "notices/source/@pine/timer#end"] {
        let field = find(key);
        assert!(matches!(field.control, Control::CustomEditor { .. }), "{key}");
        assert!(field.changed(), "{key}");
        assert!(field.turn(Lang::En).is_some_and(|turn| !turn.is_empty()), "{key}");
    }

    let lake = find("notices/source/@lake/timer#end");
    assert!(matches!(lake.control, Control::Custom(_)));
    assert!(!lake.changed());

    let from = snapshot.raw.clone().unwrap();
    page.attempts.insert(
        MODE.into(),
        Attempt {
            change: Change { from: Arc::clone(&from), target: Setting::Mode(Mode::Line), undo: false },
            result: None,
            confirmed: false,
        },
    );
    page.undo = Some((
        PAUSED.into(),
        Change { from, target: Setting::Paused(false), undo: true },
    ));
    let blocked_groups = page.sections(&snapshot, Lang::Zh);
    let blocked_fields: Vec<_> = blocked_groups.iter().flat_map(|section| &section.fields).collect();
    let blocked_mode = blocked_fields.iter().find(|field| field.key == MODE).unwrap();
    assert!(!blocked_mode.blocked.is_empty());
    assert!(matches!(blocked_mode.control, Control::Select { .. }));
    assert!(blocked_fields.iter().all(|field| {
        !field.key.starts_with(RESOLVE) || matches!(field.control, Control::Custom(_)) && !field.changed()
    }));
}

#[gpui::test]
fn custom_notice_resets_guard_against_reinstall_runtime_swap_and_stale_reloads(cx: &mut TestAppContext) {
    let (home, runtime, kept, desk) = desk_with_timers();
    let kernel = desk.plugin_kernel().unwrap();
    let pine_key: SharedString = "notices/source/@pine/timer#end".into();
    let lake_key: SharedString = "notices/source/@lake/timer#end".into();
    kept.set(
        "notices",
        &json!({
            "paused": true,
            "mode": "panel",
            "panel_seconds": 5,
            "wishes": { "sources_off": [["@pine/timer", "end"]] }
        }),
    )
    .unwrap();
    let writes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = Arc::clone(&writes);
    kept.on_change(move |part| {
        if part == "notices" {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    });

    let opened = OpenFresh { source: desk.clone(), kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(NOTICES.into(), window, cx));
    cx.run_until_parked();

    let custom_reset = |view: &gpui::Entity<FreshSettings>, key: &str, cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |view, _| {
            view.notices
                .sections(&view.known.notices, Lang::Zh)
                .into_iter()
                .flat_map(|section| section.fields)
                .find(|field| field.key == key)
                .and_then(|field| {
                    if let Control::CustomEditor { reset, .. } = field.control {
                        Some(reset)
                    } else {
                        None
                    }
                })
                .unwrap()
        })
    };

    let press = custom_reset(&view, SECONDS, cx);
    cx.update(|window, cx| press(window, cx));
    cx.run_until_parked();
    assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(desk.notices().0.panel_seconds, 8);
    view.update_in(cx, |view, window, cx| view.decide_notice(&SECONDS.into(), Action::Undo, window, cx));
    cx.run_until_parked();
    assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(desk.notices().0.panel_seconds, 5);

    view.update_in(cx, |view, window, cx| view.go(crate::fresh::pages::SOURCES.into(), window, cx));
    cx.run_until_parked();
    let press = custom_reset(&view, &pine_key, cx);
    cx.update(|window, cx| press(window, cx));
    cx.run_until_parked();
    assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 3);
    assert!(desk.notices().0.wishes.sources_off.is_empty());
    view.update_in(cx, |view, window, cx| view.decide_notice(&pine_key, Action::Undo, window, cx));
    cx.run_until_parked();
    assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 4);
    assert_eq!(desk.notices().0.wishes.sources_off.len(), 1);

    view.update_in(cx, |view, window, cx| {
        let from = view.known.notices.raw.clone().unwrap();
        let on = Setting::Source(("@lake/timer".into(), "end".into()), Some(true));
        view.start_notice(lake_key.clone(), from, on, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 5);
    let reset_lake = custom_reset(&view, &lake_key, cx);
    cx.update(|window, cx| reset_lake(window, cx));
    cx.run_until_parked();
    assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 6);
    assert!(desk.notices().0.wishes.sources_on.is_empty());

    let stale_before_reinstall = custom_reset(&view, &pine_key, cx);
    install_timer(&runtime, &kernel, home.path(), "@pine/timer", fuyu_api::PluginRuntime::Rust);
    cx.update(|window, cx| stale_before_reinstall(window, cx));
    cx.run_until_parked();
    assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 6);
    assert_eq!(desk.notices().0.wishes.sources_off.len(), 1);
    view.update_in(cx, |view, window, cx| {
        assert!(view.notices.undo.as_ref().is_none_or(|(key, _)| *key != pine_key));
        assert_eq!(
            view.notices.choices(&pine_key, &view.notices.attempts[&pine_key], &view.known.notices),
            (Word::NoticeReplaced, None)
        );
        view.decide_notice(&pine_key, Action::Keep, window, cx);
    });
    cx.run_until_parked();

    let stale_before_reload = custom_reset(&view, &pine_key, cx);
    install_timer(&runtime, &kernel, home.path(), "@pine/timer", fuyu_api::PluginRuntime::Node);
    view.update_in(cx, |view, _, cx| view.reload(cx));
    cx.run_until_parked();
    cx.update(|window, cx| stale_before_reload(window, cx));
    cx.run_until_parked();
    assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 6);
    view.read_with(cx, |view, _| assert!(!view.notices.attempts.contains_key(&pine_key)));
}

#[test]
fn notice_undo_history_is_capped_at_most_and_source_titles_are_localized() {
    let home = tempfile::tempdir().unwrap();
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let raw = Snapshot::read(&desk).raw.unwrap();
    let mut page = Page::default();
    for index in 0..(super::super::undo::MOST + 10) {
        let change = Change {
            from: Arc::clone(&raw),
            target: Setting::Paused(index % 2 == 0),
            undo: true,
        };
        page.push_older((PAUSED.into(), change));
    }
    assert_eq!(page.older.len(), super::super::undo::MOST);
    let snapshot = Snapshot {
        sources: sources::available(vec![offer("@north/clock#ring")]),
        ..Snapshot::default()
    };
    let target = Setting::Source(("@north/clock".into(), "ring".into()), Some(true));
    assert_eq!(target.title(&snapshot, &raw, Lang::Zh).as_ref(), "时钟 · 闹铃");
    assert_eq!(target.title(&snapshot, &raw, Lang::En).as_ref(), "Clock · Alarm");
}
