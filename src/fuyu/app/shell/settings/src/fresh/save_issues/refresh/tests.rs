use std::sync::Arc;

use app_kernel::{Preferences, Status};
use app_kit::{Spec, Theme, form::{FormTyped, Value}, install};
use app_shell_core::settings::Language;
use futures::{FutureExt, channel::oneshot};
use fuyu_api::{PluginRuntime, SettingKind};
use gpui::TestAppContext;
use serde_json::json;

use super::super::{FreshSettings, GENERAL, SaveIssues, SaveOutcome, SaveTarget, Setting};
use crate::{
    Desk, OpenFresh, Source, language, spec,
    tests::{entry, lock, setting, source::{Said, Told, card}},
};

fn language_request() -> SaveTarget {
    SaveTarget::Language { original: Language::System, proposed: Language::English }
}

#[gpui::test]
fn typing_during_a_previous_windows_check_still_submits_once_on_leave(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let source = Arc::new(Told::default());
    let plugin = "@one/first";
    let mut first = card(plugin, Status::Running);
    first.runtime = PluginRuntime::Node;
    lock(&source.facts).cards = vec![first];
    lock(&source.facts).entries = vec![entry(plugin, vec![setting("note", SettingKind::Text, json!(""))])];
    *lock(&source.plugins) = Some(Default::default());
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let opened = OpenFresh { source: source.clone(), kept, island: None };
    let log = SaveIssues::default();
    let old = log.window().begin(language_request());
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (shown, cx) = cx.add_window_view(move |window, cx| {
        let mut view = FreshSettings::new(opened, window, cx);
        view.watch_saves(log, window, cx);
        view
    });
    cx.run_until_parked();
    let (release, held) = oneshot::channel();
    let read = shown.update_in(cx, |view, window, cx| {
        view.go("plugin:@one/first".into(), window, cx);
        view.writing = cx.spawn(async move |_, _| held.await.unwrap()).shared();
        view.reading.get()
    });
    old.finish(SaveOutcome::NotWritten);
    cx.run_until_parked();
    shown.update_in(cx, |view, window, cx| {
        assert!(!view.general.saving(language::KEY));
        let review = view.issues.as_ref().unwrap();
        let entry = &review.shown.entries[0];
        assert!(review.checking);
        assert!(review.value(entry, &view.known).is_none());
        assert!(review.retry(entry, &view.known).is_none());
        let typed = FormTyped { key: spec::key(plugin, "note"), value: Some(Value::Text("sample".into())) };
        view.note_typed(&view.form.clone(), &typed, window, cx);
        view.go(GENERAL.into(), window, cx);
    });
    release.send(()).unwrap();
    cx.run_until_parked();
    shown.read_with(cx, |view, _| {
        assert_eq!(view.reading.get(), read);
        let review = view.issues.as_ref().unwrap();
        let entry = &review.shown.entries[0];
        assert!(!review.checking);
        assert_eq!(review.value(entry, &view.known), Some(Setting::Language(Language::System)));
        assert!(review.retry(entry, &view.known).is_some());
    });
    assert_eq!(source.take(), [Said::Set(plugin.into(), "note".into(), Some(json!("sample")))]);
}

#[gpui::test]
fn merged_receipts_refresh_general_values_and_recheck_retry_eligibility(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    let log = desk.save_issues().unwrap();
    let old = log.window();
    let visibility = old.begin(SaveTarget::IslandShown { original: true, proposed: false });
    let language = old.begin(language_request());
    let opened = OpenFresh { source: desk.clone(), kept: kept.clone(), island: None };
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (shown, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    cx.run_until_parked();
    let read = shown.read_with(cx, |view, _| view.reading.get());
    kept.set("island_off", &true).unwrap();
    visibility.finish(SaveOutcome::Saved);
    desk.set_language(Language::Chinese).unwrap();
    language.finish(SaveOutcome::NotWritten);
    cx.run_until_parked();
    shown.read_with(cx, |view, _| {
        assert_eq!(view.reading.get(), read);
        assert!(view.known.island_off);
        assert!(view.general.outstanding.is_empty());
        let review = view.issues.as_ref().unwrap();
        let entry = review.shown.entries.iter().find(|entry| entry.target == language_request()).unwrap();
        assert_eq!(review.value(entry, &view.known), Some(Setting::Language(Language::Chinese)));
        assert!(review.retry(entry, &view.known).is_none());
    });
    desk.set_language(Language::System).unwrap();
    shown.update(cx, |view, cx| view.reload(cx));
    cx.run_until_parked();
    shown.read_with(cx, |view, _| {
        assert_eq!(view.known.language, Language::System);
        let review = view.issues.as_ref().unwrap();
        let entry = review.shown.entries.iter().find(|entry| entry.target == language_request()).unwrap();
        assert!(review.retry(entry, &view.known).is_none());
    });
}
