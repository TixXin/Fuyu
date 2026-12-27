use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Spec, Theme};
use gpui::TestAppContext;
use serde_json::json;

use super::*;
use crate::{Desk, NoticeEdit, NoticeSourceEdit, fresh::OpenFresh, pages::GENERAL, tests::words};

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
        let fields = sections(&snapshot, Lang::En).pop().unwrap().fields;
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
        assert_eq!(view.form.read(cx).value(MODE), Some(Value::Text("banner".into())));
    });
    cx.run_until_parked();
    assert_eq!(kept.get::<serde_json::Value>("notices").unwrap().unwrap(),
        json!({"paused": true, "mode": "panel", "panel_seconds": 6}));
    view.update_in(cx, |view, _, cx| {
        assert_eq!(view.form.read(cx).value(PAUSED), Some(Value::Flag(true)));
        assert_eq!(view.form.read(cx).value(SECONDS), Some(Value::Number(6.0)));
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
        assert_eq!(view.form.read(cx).value(MODE), Some(Value::Text("banner".into())));
        view.notice_event(&change(&format!("{RESOLVE}{MODE}"), "apply"), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(source.notices().0.mode, Mode::Line);
    assert_eq!(source.notices().0.panel_seconds, 6);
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
        view.notice_event(&change(&format!("{RESOLVE}{PAUSED}"), "apply"), window, cx);
    });
    cx.run_until_parked();
    assert!(source.notices().0.paused);
}

#[test]
fn a_receipt_must_match_the_latest_value_and_an_unchanged_write_is_not_a_save() {
    let mut snapshot = Snapshot::default();
    let mut page = Page::default();
    page.attempts.insert(MODE.into(), Attempt { target: Setting::Mode(Mode::Panel), result: None });
    snapshot.values.mode = Mode::Panel;
    page.received(MODE, Ok(NoticeSave::Unchanged), &snapshot);
    let style = &page.sections(&snapshot, Lang::En)[1].fields[0];
    assert_eq!(style.help, Word::NoticeUnchanged.text(Lang::En));
    snapshot.values.mode = Mode::Line;
    page.attempts.insert(MODE.into(), Attempt { target: Setting::Mode(Mode::Banner), result: None });
    page.received(MODE, Ok(NoticeSave::Saved), &snapshot);
    let fields = &page.sections(&snapshot, Lang::En)[1].fields;
    assert_eq!(fields[0].control.value(), Some(Value::Text("line".into())));
    assert_eq!(fields[1].title, Word::ChangedOutside.text(Lang::En));
    assert!(fields[1].help.contains("Banner"));
}

#[test]
fn failed_writes_remain_actionable_after_a_refresh_and_never_claim_success() {
    for (reason, word) in [
        (NoticeSaveError::WriteFailed, Word::NotSaved),
        (NoticeSaveError::Unavailable, Word::NoticeUnavailable),
        (NoticeSaveError::InvalidData, Word::NoticeInvalid),
    ] {
        let snapshot = Snapshot::default();
        let mut page = Page::default();
        page.attempts.insert(PAUSED.into(), Attempt { target: Setting::Paused(true), result: None });
        page.received(PAUSED, Err(reason), &snapshot);
        page.reloaded(&snapshot);
        let rows = page.sections(&snapshot, Lang::En);
        let row = rows.iter().flat_map(|s| &s.fields).find(|f| f.title == word.text(Lang::En)).unwrap();
        if reason == NoticeSaveError::InvalidData {
            assert_eq!(row.key, RELOAD);
        } else {
            assert_eq!(rows[0].fields[0].control.value(), Some(Value::Flag(false)));
            assert!(matches!(&row.control, Control::Choice { options, .. }
                if options.iter().any(|opt| opt.label == Word::RetrySetting.text(Lang::En))));
        }
    }
}
