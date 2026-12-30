use std::sync::{Arc, Mutex};

use app_kernel::Preferences;
use app_kit::{Spec, Theme, form::{FormEvent, Value}, install};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{FreshSettings, GENERAL, Setting, startup};
use crate::{
    AtLogin::{self, Blocked, Off, On},
    Desk, LoginItem, OpenFresh, SaveOutcome, SaveTarget, Source, tests::lock,
};

struct Item {
    value: Mutex<AtLogin>,
    writes: Mutex<Vec<bool>>,
    approval: bool,
    opened: Mutex<usize>,
    fail_with: Mutex<Option<String>>,
}

impl LoginItem for Item {
    fn now(&self) -> Option<AtLogin> {
        Some(*lock(&self.value))
    }

    fn set(&self, on: bool) -> Result<(), String> {
        lock(&self.writes).push(on);
        if let Some(err) = lock(&self.fail_with).clone() {
            return Err(err);
        }
        *lock(&self.value) = match (on, self.approval) {
            (true, true) => Blocked,
            (true, false) => On,
            (false, _) => Off,
        };
        Ok(())
    }

    fn open_settings(&self) -> bool {
        *lock(&self.opened) += 1;
        true
    }
}

struct Window {
    _folder: tempfile::TempDir,
    desk: Arc<Desk>,
    item: Arc<Item>,
    shown: Entity<FreshSettings>,
}

fn open(cx: &mut TestAppContext, value: AtLogin, approval: bool) -> (Window, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    let item = Arc::new(Item {
        value: Mutex::new(value),
        writes: Mutex::default(),
        approval,
        opened: Mutex::default(),
        fail_with: Mutex::default(),
    });
    desk.login_ready(item.clone());
    let opened = OpenFresh { source: desk.clone(), kept, island: None };
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (shown, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    cx.run_until_parked();
    shown.update_in(cx, |view, window, cx| view.go(GENERAL.into(), window, cx));
    (Window { _folder: folder, desk, item, shown }, cx)
}

fn switch(on: bool) -> FormEvent {
    FormEvent::Change { key: startup::KEY.into(), value: Value::Flag(on) }
}

#[gpui::test]
fn reversing_before_the_queue_runs_avoids_both_system_writes(cx: &mut TestAppContext) {
    let (case, cx) = open(cx, Off, false);
    let saves = case.desk.login_saves().unwrap();
    let earlier = saves.begin(Off, true);
    let log = case.desk.save_issues().unwrap();
    case.shown.update_in(cx, |view, window, cx| {
        view.general_event(&switch(true), window, cx);
        assert!(!saves.is_current(&earlier));
        assert_eq!(view.form.read(cx).value(startup::KEY), Some(Value::Flag(true)));
        view.general_event(&switch(true), window, cx);
        assert_eq!(log.view().entries.len(), 1);
        view.general_event(&switch(false), window, cx);
        assert_eq!(log.view().entries.len(), 2);
        assert_eq!(view.form.read(cx).value(startup::KEY), Some(Value::Flag(false)));
    });
    cx.run_until_parked();
    assert!(lock(&case.item.writes).is_empty());
    assert_eq!(case.item.now(), Some(Off));
    assert!(log.view().entries.iter().all(|entry| entry.outcome.is_some_and(|outcome| !outcome.needs_attention())));
    case.shown.read_with(cx, |view, _| assert!(view.general.undo.is_none()));
}

#[gpui::test]
fn restoring_from_the_changes_panel_cannot_override_a_newer_request(cx: &mut TestAppContext) {
    let (case, cx) = open(cx, On, false);
    let log = case.desk.save_issues().unwrap();
    let saves = case.desk.login_saves().unwrap();
    let next = case.shown.update_in(cx, |view, window, cx| {
        view.topic_change(startup::KEY, &Value::Flag(false), window, cx);
        assert_eq!(log.view().entries.len(), 1);
        assert!(view.general.undo.is_none());
        saves.begin(Off, true)
    });
    cx.run_until_parked();
    assert!(saves.is_current(&next));
    assert!(lock(&case.item.writes).is_empty());
    assert_eq!(log.view().entries[0].outcome, Some(SaveOutcome::Cancelled));
    case.shown.read_with(cx, |view, _| assert_eq!(view.known.facts.at_login, Some(On)));
}

#[gpui::test]
fn undo_checks_for_an_external_change_even_when_the_target_already_matches(cx: &mut TestAppContext) {
    let (case, cx) = open(cx, Off, false);
    case.shown.update_in(cx, |view, window, cx| view.general_event(&switch(true), window, cx));
    cx.run_until_parked();
    *lock(&case.item.value) = Off;
    case.shown.update_in(cx, |view, window, cx| {
        let undo = view.general.undo.unwrap();
        assert_eq!(undo.to, Setting::Login(Off));
        view.save_general(undo, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(*lock(&case.item.writes), [true]);
    let issues = case.desk.save_issues().unwrap().view();
    let issue = issues.entries.last().unwrap();
    assert_eq!(issue.target, SaveTarget::AtLogin);
    assert_eq!(issue.outcome, Some(SaveOutcome::NeedsCheck));
    case.shown.read_with(cx, |view, _| assert!(view.general.undo.is_none()));
}

#[gpui::test]
fn rechecking_approval_does_not_submit_another_change(cx: &mut TestAppContext) {
    let (case, cx) = open(cx, Off, true);
    case.shown.update_in(cx, |view, window, cx| view.general_event(&switch(true), window, cx));
    cx.run_until_parked();
    let log = case.desk.save_issues().unwrap();
    let revision = log.view().revision;
    case.shown.update_in(cx, |view, window, cx| {
        assert_eq!(view.known.facts.at_login, Some(Blocked));
        assert!(view.general.undo.is_none());
        assert_eq!(view.form.read(cx).value(startup::KEY), None);
        view.general_event(&FormEvent::Press(startup::KEY.into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(*lock(&case.item.writes), [true]);
    assert_eq!(log.view().revision, revision);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn macos_blocked_login_opens_system_settings_without_writing(cx: &mut TestAppContext) {
    let (case, cx) = open(cx, Blocked, false);
    case.shown.update_in(cx, |view, window, cx| {
        view.general_event(&FormEvent::Press(startup::KEY.into()), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(*lock(&case.item.opened), 1);
    assert!(lock(&case.item.writes).is_empty());
}

#[gpui::test]
fn switching_page_while_saving_login_keeps_the_fine_grained_warning(cx: &mut TestAppContext) {
    let (case, cx) = open(cx, Off, false);
    *lock(&case.item.fail_with) = Some("autostart command exceeds 260 UTF-16 characters".into());
    case.shown.update_in(cx, |view, window, cx| {
        view.general_event(&switch(true), window, cx);
        view.go(crate::pages::NOTICES.into(), window, cx);
    });
    cx.run_until_parked();
    case.shown.read_with(cx, |view, _| {
        let warning = view.issues.as_ref().and_then(|review| review.login_warning.as_ref());
        assert_eq!(warning.map(|(_, _, word)| *word), Some(crate::Word::LoginPathLong));
    });
}
