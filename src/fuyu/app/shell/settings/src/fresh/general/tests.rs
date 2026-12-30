use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Spec, side_nav::NavSection};
use app_shell_core::settings::Language;
use gpui::TestAppContext;

use super::*;
use crate::{
    Desk, Source,
    fresh::{OpenFresh, SettingsLayout, pages},
    tests::{lock, source::{Said, Told}},
};

fn ids(groups: &[NavSection]) -> Vec<&str> {
    groups.iter().flat_map(|group| &group.items).map(|row| row.id.as_ref()).collect()
}

#[test]
fn search_and_changes_share_the_three_general_rows_in_both_languages() {
    let source = Told::default();
    let layout = SettingsLayout::default();
    let mut known = Known::read(&source);
    assert!(pages::Index::read(&known, Lang::Zh, &layout, &Default::default()).1.is_empty());
    known.island_off = true;
    Arc::make_mut(&mut known.facts).at_login = Some(AtLogin::On);
    known.language = Language::English;
    for lang in [Lang::Zh, Lang::En] {
        let (mut index, changes) = pages::Index::read(&known, lang, &layout, &Default::default());
        assert_eq!(ids(&changes), ["general|at-login", "general|show-island", "general|language"]);
        for (term, target) in [
            ("登录启动", "general|at-login"),
            ("startup", "general|at-login"),
            ("显示浮屿", "general|show-island"),
            ("隐藏岛", "general|show-island"),
            ("hide island", "general|show-island"),
            ("show island", "general|show-island"),
            ("island_off", "general|show-island"),
            ("跟随系统", "general|language"),
            ("English", "general|language"),
        ] {
            let hits = index.search(term);
            assert_eq!(ids(&hits).into_iter().filter(|id| *id == target).count(), 1, "{term}");
        }
    }
}

#[test]
fn an_unreadable_value_is_never_replaced_with_a_default() {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    kept.set("island_off", &"unknown").unwrap();
    kept.set("language", &"unknown").unwrap();
    let known = Known::read(&desk).checked(&kept);
    for row in sections(&known, Lang::En).into_iter().flat_map(|group| group.fields) {
        assert!(matches!(row.control, Control::Button { .. }));
        assert!(!row.changed());
    }
    let hide = Change { from: Setting::Show(true), to: Setting::Show(false), undo: false };
    let language = Change {
        from: Setting::Language(Language::System),
        to: Setting::Language(Language::Chinese),
        undo: false,
    };
    for change in [hide, language] {
        assert!(change.run(&desk, &kept).now.is_err());
    }
    for key in ["island_off", "language"] {
        assert_eq!(kept.get::<String>(key).unwrap().as_deref(), Some("unknown"));
    }
}

#[test]
fn an_acknowledgement_without_system_approval_is_not_a_saved_change() {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let source = Told::default();
    lock(&source.facts).at_login = Some(AtLogin::Blocked);
    let change = Change { from: Setting::Login(AtLogin::Blocked), to: Setting::Login(AtLogin::On), undo: false };
    let receipt = change.run(&source, &kept);
    assert_eq!(source.take(), [Said::AtLogin(true)]);
    assert!(matches!(receipt.result, Outcome::Pending));
    assert_eq!(receipt.now, Ok(change.from));
    assert!(change.reverse().is_none());
}

#[gpui::test]
fn queued_changes_survive_a_reread_and_undo_checks_for_external_edits(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let source = Arc::new(Desk::new(kept.clone()));
    let opened = OpenFresh { source: source.clone(), kept: kept.clone(), island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.go(GENERAL.into(), window, cx);
        for (key, value) in [(SHOW, Value::Flag(false)), (language::KEY, Value::Text("en".into()))] {
            view.general_event(&FormEvent::Change { key: key.into(), value }, window, cx);
            view.reload(cx);
        }
    });
    cx.run_until_parked();
    assert_eq!(kept.get::<bool>("island_off").unwrap(), Some(true));
    assert_eq!(source.language().0, Language::English);
    view.update_in(cx, |view, window, cx| {
        assert_eq!(view.form.read(cx).value(SHOW), Some(Value::Flag(false)));
        let undo = view.general.undo.unwrap();
        view.save_general(undo, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(source.language().0, Language::System);
    view.update_in(cx, |view, window, cx| {
        assert!(view.general.undo.is_some_and(|undo| undo.to == Setting::Show(true)));
        view.general_event(&FormEvent::Change { key: language::KEY.into(), value: Value::Text("zh".into()) }, window, cx);
    });
    cx.run_until_parked();
    source.set_language(Language::English).unwrap();
    view.update_in(cx, |view, window, cx| view.save_general(view.general.undo.unwrap(), window, cx));
    cx.run_until_parked();
    assert_eq!(source.language().0, Language::English);
    view.update_in(cx, |view, _, cx| {
        assert!(view.general.undo.is_some_and(|undo| undo.to == Setting::Show(true)));
        assert_eq!(view.form.read(cx).value(language::KEY), Some(Value::Text("en".into())));
    });
}

#[test]
fn undo_history_is_capped_at_most() {
    let mut general = General::default();
    for index in 0..(super::super::undo::MOST + 10) {
        let (from, to) = if index % 2 == 0 {
            (Setting::Show(true), Setting::Show(false))
        } else {
            (Setting::Show(false), Setting::Show(true))
        };
        general.push_older(Change { from, to, undo: true });
    }
    assert_eq!(general.older.len(), super::super::undo::MOST);
}
