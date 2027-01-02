use app_kernel::Preferences;
use app_kit::{Spec, Theme, form::Control};
use gpui::TestAppContext;
use serde_json::json;

use super::*;
use crate::{Desk, fresh::{OpenFresh, SettingsLayout, known::Known, pages}, pages::{GENERAL, LOOK}};

const SIZE: &str = "look/font_scale";
const WHOLE: &str = "look/island_opacity";

#[test]
fn a_bad_field_blocks_only_that_row_and_an_unreadable_group_has_no_edits() {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    let page = Page { fonts: Some(Vec::new()), ..Page::default() };
    kept.set("look", &json!({"font_scale": "wrong", "font": "Missing Example", "opacity": 0.8})).unwrap();
    let known = Known::read(&desk);
    assert!(!page.editable(SIZE, &known.look));
    assert!(page.editable("look/opacity", &known.look));
    for lang in [Lang::Zh, Lang::En] {
        let groups = page.sections(&known.look, pages::TEXT, lang);
        let fields = &groups[0].fields;
        assert_eq!(fields[0].key, SIZE);
        assert!(matches!(fields[0].control, Control::Button { .. }));
        assert_eq!(fields[1].control.value(), Some(Value::Text("Missing Example".into())));
        assert!(fields[1].help.contains("Missing Example"));
        assert!(pages::search("Missing Example", &known, lang, &SettingsLayout::default()).is_empty());
    }
    kept.set("look", &json!("wrong")).unwrap();
    let known = Known::read(&desk);
    let fields: Vec<_> = page.sections(&known.look, LOOK, Lang::Zh).into_iter().flat_map(|group| group.fields).collect();
    assert_eq!(fields.len(), 1);
    assert!(matches!(fields[0].control, Control::Button { .. }));
    assert!(known.look.index_sections(LOOK, Lang::En).is_empty());
}

#[test]
fn both_indexes_point_to_the_switch_until_the_saved_choice_is_editable() {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    for blocked in [true, false] {
        kept.set("look", &json!({
            "accent_from_system": blocked, "accent": 1, "idle_dim": !blocked, "idle_dim_seconds": 45
        })).unwrap();
        let known = Known::read(&desk);
        for lang in [Lang::Zh, Lang::En] {
            let (mut index, changes) = pages::Index::read(&known, lang, &SettingsLayout::default(), &Default::default());
            for (query, row, parent) in [
                ("手动强调色", ACCENT, FOLLOW), ("Idle delay", SECONDS, IDLE),
            ] {
                let page = pages::moved(row).unwrap();
                let expected = if blocked { parent } else { row };
                let id = format!("{page}|{row}");
                assert!(changes.iter().flat_map(|group| &group.items).any(|item| item.id == id));
                assert_eq!(index.changed_target(&id), Some(expected));
                let results = index.search(query);
                assert!(results.iter().flat_map(|group| &group.items).any(|item| item.id == id));
                assert_eq!(index.target(&id), Some(expected));
            }
            let motion = index.search("animation");
            assert!(!motion.iter().flat_map(|group| &group.items).any(|item| item.id.starts_with("look")));
        }
    }
}

#[test]
fn only_a_confirmed_current_write_offers_undo() {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    let mut page = Page::default();
    let mut look = Snapshot::from(desk.read_look());
    let change = Edit {
        key: SIZE.into(),
        original: desk.read_look().unwrap(),
        value: Some(Value::Number(125.0)),
    };
    page.receive(Notice::new(1, SIZE, &look), change.run(&desk), Some(change), &mut look);
    assert!(matches!(page.notices[0].outcome, Outcome::Saved(_)));
    kept.set("look", &json!({"font_scale": 1.25, "opacity": 0.55})).unwrap();
    page.reloaded(&desk.read_look().into());
    assert!(matches!(page.notices[0].outcome, Outcome::Saved(_)));
    kept.set("look", &json!({"font_scale": 0.95})).unwrap();
    page.reloaded(&desk.read_look().into());
    assert!(matches!(page.notices[0].outcome, Outcome::Error(LookError::Conflict)));
    let receipt = LookReceipt { written: false, result: Ok(LookSave::Unchanged), latest: Err(LookError::Unavailable) };
    page.receive(Notice::new(2, IDLE, &look), receipt, None, &mut look);
    assert_eq!(page.notices.len(), 2);
    assert!(matches!(page.notices[1].outcome, Outcome::Unconfirmed));
    assert!(!page.editable(IDLE, &look));
}

#[test]
fn changing_one_row_twice_can_be_undone_twice() {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    let mut page = Page::default();
    let mut look = Snapshot::from(desk.read_look());
    for (serial, size) in [(1, 110.0), (2, 125.0)] {
        let change = Edit { key: SIZE.into(), original: desk.read_look().unwrap(), value: Some(Value::Number(size)) };
        page.receive(Notice::new(serial, SIZE, &look), change.run(&desk), Some(change), &mut look);
    }
    for (serial, size) in [(3, 110.0), (4, 100.0)] {
        let shown = page.notices.pop().unwrap();
        let prior = if shown.is_saved() { shown } else { page.older.remove(page.next_undo(&look).unwrap()) };
        let Outcome::Saved(undo) = prior.outcome else { panic!() };
        let mut notice = Notice::new(serial, SIZE, &look);
        notice.target_row = undo.restored_row().map(Box::new);
        notice.intent = prior.intent.undo();
        page.receive(notice, undo.undo(), None, &mut look);
        assert!(matches!(page.notices[0].outcome, Outcome::Undone));
        assert_eq!(look.raw.as_ref().unwrap().value(SIZE), Ok(Value::Number(size)));
    }
    assert!(page.next_undo(&look).is_none());
}

#[gpui::test]
fn moving_does_not_save_and_an_external_change_during_a_drag_survives_navigation(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    kept.set("settings-ground", &"soft-light").unwrap();
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source: source.clone(), kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.go(pages::MATERIAL.into(), window, cx);
        for value in [70.0, 60.0, 55.0] {
            view.form.update(cx, |_, cx| cx.emit(FormMoved { key: WHOLE.into(), value }));
        }
    });
    cx.run_until_parked();
    assert_eq!(kept.get::<serde_json::Value>("look").unwrap(), None);
    kept.set("look", &json!({"island_opacity": 0.85, "idle_dim": true, "material": "clear"})).unwrap();
    view.update_in(cx, |view, _, cx| view.reload(cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        for (key, value) in [(WHOLE, 55.0), ("look/opacity", 65.0)] {
            view.body_event(&FormEvent::Change { key: key.into(), value: Value::Number(value) }, window, cx);
        }
        view.go(GENERAL.into(), window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        assert_eq!(view.at, GENERAL);
        assert_eq!(view.form.read(cx).value(WHOLE), None);
        view.go(pages::MATERIAL.into(), window, cx);
        assert_eq!(view.form.read(cx).value(WHOLE), Some(Value::Number(85.0)));
        assert!(view.appearance.notices.iter().any(|notice| notice.key == WHOLE
            && matches!(notice.outcome, Outcome::Error(LookError::Conflict))));
        assert_eq!(view.form.read(cx).value("look/opacity"), Some(Value::Number(65.0)));
    });
    assert_eq!(kept.get::<String>("settings-ground").unwrap().as_deref(), Some("soft-light"));
    assert_eq!(kept.get::<serde_json::Value>("look").unwrap().unwrap(),
        json!({"island_opacity": 0.85, "idle_dim": true, "material": "clear", "opacity": 0.65}));
}

#[test]
fn brief_sections_keep_dynamic_diagnostics_and_drop_static_help() {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    kept.set("look", &json!({
        "base": 0x11_22_33,
        "font": "Missing Example",
        "accent_from_system": true,
        "idle_dim": false,
        "opacity": 0.8
    })).unwrap();
    let known = Known::read(&desk);
    let page = Page {
        fonts: Some(Vec::new()),
        comfort: Some(Comfort { less_see_through: true, accent: None, ..Comfort::default() }),
        ..Page::default()
    };
    let colors = page.brief_sections(&known.look, pages::COLORS, Lang::Zh);
    assert!(colors[0].hint.is_empty());
    let find = |groups: &[app_kit::form::Section], key: &str| {
        groups.iter().flat_map(|g| &g.fields).find(|f| f.key == key).cloned()
    };
    assert_eq!(find(&colors, "look/shade").unwrap().help, Word::LookOverride.shared(Lang::Zh));
    assert_eq!(find(&colors, FOLLOW).unwrap().help, Word::LookAccentFallback.shared(Lang::Zh));
    assert_eq!(find(&colors, "look/base").unwrap().help, Word::LookBase.shared(Lang::Zh));

    let text = page.brief_sections(&known.look, pages::TEXT, Lang::Zh);
    assert!(find(&text, FONT).unwrap().help.contains("Missing Example"));

    let material = page.brief_sections(&known.look, pages::MATERIAL, Lang::Zh);
    assert_eq!(material[0].hint, Word::LookSolid.shared(Lang::Zh));
    assert!(find(&material, "look/opacity").unwrap().help.is_empty());
    assert!(find(&material, IDLE).unwrap().help.contains("30"));

    let fade = page.brief_sections(&known.look, pages::FADE, Lang::Zh);
    assert!(fade.iter().all(|g| g.hint.is_empty() && g.fields.iter().all(|f| f.help.is_empty())));
}

#[test]
fn fonts_accessor_drives_face_family_resolution() {
    let mut page = Page::default();
    assert!(page.fonts().is_none());
    page.fonts = Some(vec!["Consolas".to_owned(), "SimSun".to_owned()]);
    let fonts = page.fonts().unwrap();
    assert_eq!(app_shell_core::settings::Face::Mono.family(fonts), Some("Consolas"));
    assert_eq!(app_shell_core::settings::Face::Serif.family(fonts), Some("SimSun"));
}

#[gpui::test]
fn side_edits_keep_undo_stack_validate_short_hex_and_undo_after_corner_fades(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source, kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.stage.side = Side::Closed;
        view.go(pages::COLORS.into(), window, cx);
    });
    cx.run_until_parked();
    for (key, color) in [
        ("look/base", 0x11_22_33),
        ("look/accent", 0x44_55_66),
        ("look/ink", 0xAA_BB_CC),
    ] {
        let value = Value::Text(format!("#{color:06X}").into());
        view.update_in(cx, |view, window, cx| {
            view.body_event(&FormEvent::Change { key: key.into(), value }, window, cx);
        });
        cx.run_until_parked();
    }
    view.update_in(cx, |view, window, cx| {
        assert_eq!(view.dresses.len(), 3);
        assert!(view.tab_undoable());
        assert!(reset::side_override(&view.known.look.shown, Side::Closed, "base"));
        assert!(!reset::side_override(&view.known.look.shown, Side::Closed, "shade"));
        view.body_event(&FormEvent::Change { key: "look/base".into(), value: Value::Text("#FFF".into()) }, window, cx);
        assert!(view.problem.is_some());
        assert_eq!(view.dresses.len(), 3);
        assert_eq!(view.known.look.shown.when_closed.get("base"), Some(&json!(0x11_22_33)));
        window.blur(cx);
    });
    cx.executor().advance_clock(std::time::Duration::from_secs(10));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let undo_key = if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" };
    for left in [2, 1, 0] {
        cx.simulate_keystrokes(undo_key);
        cx.run_until_parked();
        view.read_with(cx, |view, _| assert_eq!(view.dresses.len(), left));
    }
    view.read_with(cx, |view, _| {
        assert!(!view.tab_undoable());
        assert!(!reset::side_override(&view.known.look.shown, Side::Closed, "base"));
    });
}

#[gpui::test]
fn reloading_with_a_seconds_draft_runs_reload_and_flags_external_conflict(cx: &mut TestAppContext) {
    use app_kit::form::FormTyped;
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    kept.set("look", &json!({"idle_dim": true, "idle_dim_seconds": 30, "opacity": 2.0})).unwrap();
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source, kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go(pages::MATERIAL.into(), window, cx));
    cx.run_until_parked();

    let before_reading = view.read_with(cx, |view, _| view.reading.get());
    view.update_in(cx, |view, window, cx| {
        view.seconds_typed(&FormTyped { key: SECONDS.into(), value: Some(Value::Number(45.0)) }, window, cx);
        view.appearance_event(&FormEvent::Change { key: SECONDS.into(), value: Value::Number(45.0) }, window, cx);
        assert!(view.appearance.pending.contains(SECONDS));
        view.appearance_event(&FormEvent::Press("look/opacity".into()), window, cx);
        assert!(view.reading.get() > before_reading);
    });
    cx.run_until_parked();
    assert_eq!(kept.get::<serde_json::Value>("look").unwrap().unwrap()["idle_dim_seconds"], json!(45.0));

    view.update_in(cx, |view, window, cx| {
        view.seconds_typed(&FormTyped { key: SECONDS.into(), value: Some(Value::Number(50.0)) }, window, cx);
    });
    kept.set("look", &json!({"idle_dim": true, "idle_dim_seconds": 60, "opacity": 2.0})).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.appearance_event(&FormEvent::Press("look/opacity".into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(kept.get::<serde_json::Value>("look").unwrap().unwrap()["idle_dim_seconds"], json!(60));
    view.read_with(cx, |view, _| {
        assert!(view.appearance.notices.iter().any(|notice| notice.key == SECONDS
            && matches!(notice.outcome, Outcome::Error(LookError::Conflict))));
    });
}

#[gpui::test]
fn reloading_in_side_view_or_from_reload_button_keeps_keyboard_focus_off_the_floor(cx: &mut TestAppContext) {
    use app_kit::input::{EditorFocus, editor_focus};
    use gpui::{Role, px, size};
    use crate::tests::screen::{press, wait};
    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source: source.clone(), kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    cx.simulate_resize(size(px(1100.0), px(900.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();

    view.update_in(cx, |view, window, cx| {
        view.stage.side = Side::Closed;
        view.go(pages::COLORS.into(), window, cx);
    });
    wait(cx);
    let before_rows = view.read_with(cx, |view, _| view.rows.clone());
    view.update_in(cx, |view, _, cx| view.reload(cx));
    wait(cx);
    let after_rows = view.read_with(cx, |view, _| view.rows.clone());
    assert_eq!(before_rows, after_rows);

    kept.set("look", &json!("wrong")).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.stage.side = Side::Open;
        view.go(pages::TEXT.into(), window, cx);
        view.reload(cx);
    });
    wait(cx);
    kept.set("look", &json!({"font_scale": 1.0})).unwrap();
    press(cx, Role::Button, "Reload");
    wait(cx);
    assert!(cx.update(|window, cx| {
        editor_focus(window, cx) != EditorFocus::Floor
            && window.focused(cx).is_some_and(|focused| focused.is_rendered(window))
    }));
}

#[gpui::test]
fn in_flight_side_save_keeps_slider_and_preview_aligned_and_blocks_cross_side_edits(cx: &mut TestAppContext) {
    use futures::{FutureExt, channel::oneshot};
    use crate::tests::screen::wait;

    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    kept.set("island", &json!({"trigger": "preview"})).unwrap();
    kept.set("look", &json!({"material": "frosted", "when_closed": {"opacity": 0.63}})).unwrap();
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source, kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    wait(cx);

    view.update_in(cx, |view, window, cx| {
        view.stage.side = Side::Closed;
        view.go(pages::MATERIAL.into(), window, cx);
    });
    wait(cx);

    let (release, held) = oneshot::channel();
    view.update_in(cx, |view, window, cx| {
        view.writing = cx.spawn(async move |_, _| held.await.unwrap()).shared();
        let row = view.rows.iter().find(|r| side::field_key(r) == "look/opacity").unwrap().clone();
        view.body_event(&FormEvent::Change { key: row, value: Value::Number(90.0) }, window, cx);
        assert_eq!(view.picture_look().on(Side::Closed).opacity, 0.9);
        let row = view.rows.iter().find(|r| side::field_key(r) == "look/opacity").unwrap().clone();
        assert_eq!(view.form.read(cx).value(&row), Some(Value::Number(90.0)));
        let sections = view.body_spec(&Theme::of(cx)).unwrap().sections;
        let mut copy = sections;
        view.show_worn_colors(&mut copy, cx);
        let op = copy.iter().flat_map(|s| &s.fields).find(|f| side::field_key(&f.key) == "look/opacity").unwrap();
        assert!(!op.blocked.is_empty());
        assert_eq!(op.control.value(), Some(Value::Number(90.0)));

        view.appearance.sides.visit += 1;
        view.change_side(Side::Peek, window, cx);
        view.appearance.sides.visit += 1;
        view.change_side(Side::Closed, window, cx);
        assert_eq!(view.picture_look().on(Side::Closed).opacity, 0.9);
    });
    release.send(()).unwrap();
    wait(cx);
    assert_eq!(kept.get::<serde_json::Value>("look").unwrap().unwrap()["when_closed"]["opacity"], json!(0.9));
}

#[gpui::test]
fn releasing_side_slider_while_other_side_reply_triggers_reload_does_not_drop_drag(cx: &mut TestAppContext) {
    use app_kit::{form::FormSlide, slider::{SlideEvent, SlideId, SlidePhase}};
    use futures::{FutureExt, channel::oneshot};
    use crate::tests::screen::wait;

    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    kept.set("island", &json!({"trigger": "preview"})).unwrap();
    kept.set("look", &json!({"material": "frosted", "when_closed": {"opacity": 0.63}})).unwrap();
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source, kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    wait(cx);

    view.update_in(cx, |view, window, cx| {
        view.stage.side = Side::Peek;
        view.go(pages::MATERIAL.into(), window, cx);
    });
    wait(cx);

    let (release_peek, held_peek) = oneshot::channel();
    view.update_in(cx, |view, window, cx| {
        view.writing = cx.spawn(async move |_, _| held_peek.await.unwrap()).shared();
        let row = view.rows.iter().find(|r| side::field_key(r) == "look/opacity").unwrap().clone();
        view.body_event(&FormEvent::Change { key: row, value: Value::Number(75.0) }, window, cx);
        view.appearance.sides.visit += 1;
        view.change_side(Side::Closed, window, cx);
    });
    cx.run_until_parked();

    let (row, form_id) = view.read_with(cx, |view, _| {
        (view.rows.iter().find(|r| side::field_key(r) == "look/opacity").unwrap().clone(), view.form.clone())
    });
    let slide_id = SlideId { control: form_id.entity_id(), sequence: 1 };
    view.update_in(cx, |view, _, cx| {
        view.look_slide(form_id.clone(), &FormSlide {
            key: row.clone(),
            event: SlideEvent { id: slide_id, phase: SlidePhase::Start, origin: Some(63.0), start: 63.0, value: 63.0 },
        }, cx);
    });

    release_peek.send(()).unwrap();
    wait(cx);
    view.update_in(cx, |view, window, cx| {
        assert!(!view.appearance.sides.busy());
        view.appearance.begin_read();
        view.worn.begin_read();
        assert!(!view.accepts_side(Side::Closed));
        view.fill(window, cx);
        view.look_slide(form_id.clone(), &FormSlide {
            key: row.clone(),
            event: SlideEvent { id: slide_id, phase: SlidePhase::Commit, origin: Some(63.0), start: 63.0, value: 80.0 },
        }, cx);
        view.body_event(&FormEvent::Change { key: row.clone(), value: Value::Number(80.0) }, window, cx);
    });
    wait(cx);
    let stored = kept.get::<serde_json::Value>("look").unwrap().unwrap();
    assert_eq!(stored["when_peek"]["opacity"], json!(0.75));
    assert_eq!(stored["when_closed"]["opacity"], json!(0.8));
}

#[gpui::test]
fn theme_conflict_reloads_look_and_theme_switch_expires_stale_face_undo(cx: &mut TestAppContext) {
    use app_shell_core::settings::{Face, PRESETS};
    use crate::{desk::theme_edit::Dress, tests::screen::wait};

    let dir = tempfile::tempdir().unwrap();
    let kept = Preferences::open(dir.path().join("settings.json")).0;
    let paper = PRESETS.iter().find(|p| p.id == "paper").unwrap();
    let obsidian = PRESETS.iter().find(|p| p.id == "obsidian").unwrap();
    let desk = Desk::new(kept.clone());
    let initial = desk.read_theme().unwrap();
    assert!(desk.edit_theme(initial.request(Dress::Colors(paper))).result.is_ok());

    let source = Arc::new(desk);
    let opened = OpenFresh { source: source.clone(), kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::make(opened, true, window, cx));
    wait(cx);

    view.update_in(cx, |view, window, cx| {
        view.appearance.fonts = Some(vec!["Inter".to_owned()]);
        view.go(pages::TEXT.into(), window, cx);
    });
    wait(cx);
    view.update_in(cx, |view, window, cx| {
        view.body_event(&FormEvent::Change { key: FONT.into(), value: Value::Text("Inter".into()) }, window, cx);
    });
    wait(cx);
    assert_eq!(source.read_look().unwrap().settings().font.as_deref(), Some("Inter"));

    view.update_in(cx, |view, window, cx| {
        view.go(pages::COLORS.into(), window, cx);
    });
    wait(cx);
    view.update_in(cx, |view, window, cx| {
        view.put_on(Dress::Colors(obsidian), window, cx);
    });
    wait(cx);
    assert!(source.read_theme().unwrap().wears(Dress::Colors(obsidian)));

    view.update_in(cx, |view, window, cx| {
        view.go(pages::MATERIAL.into(), window, cx);
    });
    wait(cx);
    view.update_in(cx, |view, window, cx| {
        view.body_event(&FormEvent::Change { key: "look/opacity".into(), value: Value::Number(75.0) }, window, cx);
    });
    wait(cx);
    view.update_in(cx, |view, window, cx| {
        view.undo_tab(window, cx);
    });
    wait(cx);
    view.update_in(cx, |view, window, cx| {
        view.undo_tab(window, cx);
    });
    wait(cx);
    assert_eq!(source.read_look().unwrap().settings().font.as_deref(), Some("Inter"));
    assert_eq!(source.read_look().unwrap().settings().face, Face::Usual);
    assert!(source.read_theme().unwrap().wears(Dress::Colors(obsidian)));

    view.update_in(cx, |view, window, cx| {
        view.go(pages::COLORS.into(), window, cx);
    });
    wait(cx);
    kept.set("look", &json!({})).unwrap();
    view.update_in(cx, |view, window, cx| {
        view.put_on(Dress::Colors(paper), window, cx);
    });
    wait(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.known.look.shown.font, None);
        assert!(view.theme_notice().is_some());
    });
}
