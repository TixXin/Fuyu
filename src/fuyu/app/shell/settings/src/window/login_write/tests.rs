use std::sync::{Arc, Mutex, mpsc};

use app_kernel::Preferences;
use app_kit::{Lang, Spec, Theme, form::Value::{Flag, Text}, install};
use app_shell_core::settings::{Language, Shade};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{Edit, SettingsWindow};
use crate::{
    AtLogin::{self, Blocked, Elsewhere, Off, On},
    Desk, LoginItem, LoginOutcome, Source, Target, Word, language, pages::GENERAL, startup, tests::lock,
};

type DuringSet = Box<dyn FnOnce(&Item) -> Result<(), String> + Send>;

#[derive(Default)]
struct Item {
    value: Mutex<Option<AtLogin>>,
    writes: Mutex<Vec<bool>>,
    during: Mutex<Option<DuringSet>>,
}

impl LoginItem for Item {
    fn now(&self) -> Option<AtLogin> {
        *lock(&self.value)
    }

    fn set(&self, on: bool) -> Result<(), String> {
        lock(&self.writes).push(on);
        *lock(&self.value) = Some(if on { On } else { Off });
        let during = lock(&self.during).take();
        during.map_or(Ok(()), |run| run(self))
    }
}

fn setup(value: Option<AtLogin>) -> (tempfile::TempDir, Arc<Desk>, Arc<Item>) {
    let home = tempfile::tempdir().unwrap();
    let desk = Arc::new(Desk::new(Preferences::open(home.path().join("settings.json")).0));
    let item = Arc::new(Item { value: Mutex::new(value), ..Item::default() });
    desk.login_ready(item.clone());
    (home, desk, item)
}

fn open(cx: &mut TestAppContext, desk: Arc<Desk>) -> (Entity<SettingsWindow>, &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let (shown, cx) = cx.add_window_view(|window, cx| {
        SettingsWindow::new(desk, Target::Page(GENERAL), window, cx)
    });
    cx.run_until_parked();
    (shown, cx)
}

fn check(
    shown: &Entity<SettingsWindow>, cx: &mut VisualTestContext, item: &Item,
    now: Option<AtLogin>, writes: &[bool], warning: Option<Word>,
) {
    cx.run_until_parked();
    assert_eq!(item.now(), now);
    assert_eq!(lock(&item.writes).as_slice(), writes);
    shown.read_with(cx, |view, cx| {
        assert_eq!(view.facts.at_login, now);
        assert_eq!(view.form.read(cx).value(startup::KEY), now.map(|value| Flag(value == On)));
        assert_eq!(view.problem, warning.map(|word| word.shared(view.lang)));
    });
}

#[gpui::test]
fn two_clicks_before_the_queue_runs_cancel_without_losing_other_edits(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Off));
    let (shown, cx) = open(cx, desk.clone());
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(startup::KEY, &Flag(true), window, cx);
        assert_eq!(view.form.read(cx).value(startup::KEY), Some(Flag(true)));
        view.change(startup::KEY, &Flag(false), window, cx);
        assert_eq!(view.form.read(cx).value(startup::KEY), Some(Flag(false)));
        view.change(language::KEY, &Text("zh".into()), window, cx);
        view.change("look/shade", &Text("light".into()), window, cx);
        view.reload(window, cx);
    }));
    check(&shown, cx, &item, Some(Off), &[], None);
    assert_eq!(desk.language().0, Language::Chinese);
    assert_eq!(desk.look().0.shade, Shade::Light);
    shown.read_with(cx, |view, _| {
        assert_eq!(view.language, Language::Chinese);
        assert_eq!(view.look.shade, Shade::Light);
    });
}

#[gpui::test]
fn a_newer_disable_wins_even_if_it_has_not_run_yet(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Off));
    let (shown, cx) = open(cx, desk.clone());
    let saves = desk.login_saves().unwrap();
    let newer = cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(true), window, cx));
        saves.begin(Off, false)
    });
    check(&shown, cx, &item, Some(Off), &[], None);
    let receipt = saves.save(&newer);
    assert_eq!(receipt.result, LoginOutcome::Unchanged);
    assert!(saves.take(&receipt));
    check(&shown, cx, &item, Some(Off), &[], None);
}

#[gpui::test]
fn a_same_value_choice_still_retires_the_earlier_request(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Off));
    let (shown, cx) = open(cx, desk.clone());
    let saves = desk.login_saves().unwrap();
    let earlier = saves.begin(Off, true);
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(startup::KEY, &Text("off".into()), window, cx);
        assert!(saves.is_current(&earlier));
        view.change(startup::KEY, &Flag(false), window, cx);
        assert!(!saves.is_current(&earlier));
    }));
    assert_eq!(saves.save(&earlier).result, LoginOutcome::Superseded);
    check(&shown, cx, &item, Some(Off), &[], None);
}

#[gpui::test]
fn a_disable_registered_inside_set_runs_after_the_confirmed_enable(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Off));
    let (shown, cx) = open(cx, desk.clone());
    let (send, receive) = mpsc::channel();
    let other = desk.clone();
    *lock(&item.during) = Some(Box::new(move |_| {
        send.send(other.login_saves().unwrap().begin(Off, false)).unwrap();
        Ok(())
    }));
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(true), window, cx)));
    check(&shown, cx, &item, Some(On), &[true], None);
    let saves = desk.login_saves().unwrap();
    let disabled = saves.save(&receive.try_recv().unwrap());
    assert_eq!(disabled.result, LoginOutcome::Saved);
    assert!(saves.take(&disabled));
    cx.update(|window, cx| shown.update(cx, |view, cx| view.reload(window, cx)));
    check(&shown, cx, &item, Some(Off), &[true, false], None);
}

#[gpui::test]
fn a_changed_copy_is_not_overwritten_and_late_approval_clears_only_the_pending_notice(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Off));
    let (shown, cx) = open(cx, desk.clone());
    let changed = cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(startup::KEY, &Flag(true), window, cx);
        *lock(&item.value) = Some(Elsewhere);
        let Some(Edit::Waiting(request)) = &view.login_edit else { panic!() };
        desk.login_saves().unwrap().save(request)
    }));
    check(&shown, cx, &item, Some(Elsewhere), &[], Some(Word::ChangedOutside));
    *lock(&item.during) = Some(Box::new(|item| {
        *lock(&item.value) = Some(Blocked);
        Ok(())
    }));
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(true), window, cx)));
    let pending = if cfg!(target_os = "macos") { Word::LoginPendingMac } else { Word::LoginPending };
    check(&shown, cx, &item, Some(Blocked), &[true], Some(pending));
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| {
            view.receive_login(Some(changed), window, cx);
        });
        install(Theme::new(&Spec { lang: Lang::Zh, ..Spec::default() }), cx);
        window.refresh();
    });
    check(&shown, cx, &item, Some(Blocked), &[true], Some(pending));
    shown.read_with(cx, |view, _| assert_eq!(view.lang, Lang::Zh));
    *lock(&item.value) = Some(On);
    cx.update(|window, cx| shown.update(cx, |view, cx| view.reload(window, cx)));
    check(&shown, cx, &item, Some(On), &[true], None);
}

#[gpui::test]
fn failure_reads_back_the_other_copy_and_unread_never_starts_a_write(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Blocked));
    let (shown, cx) = open(cx, desk.clone());
    *lock(&item.during) = Some(Box::new(|item| {
        *lock(&item.value) = Some(Elsewhere);
        Err("executable path is not valid UTF-8".into())
    }));
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(true), window, cx)));
    check(&shown, cx, &item, Some(Elsewhere), &[true], Some(Word::LoginPathInvalid));
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(true), window, cx));
        *lock(&item.value) = None;
    });
    check(&shown, cx, &item, None, &[true], Some(Word::LoginUnknown));
    let saves = desk.login_saves().unwrap();
    let other = saves.begin(Off, false);
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(true), window, cx)));
    assert!(saves.is_current(&other));
    check(&shown, cx, &item, None, &[true], Some(Word::LoginUnknown));
}

#[gpui::test]
fn the_old_window_cannot_take_the_other_windows_disable_receipt(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Off));
    let (shown, cx) = open(cx, desk.clone());
    let saves = desk.login_saves().unwrap();
    for (before, writes) in [(Off, &[][..]), (On, &[false][..])] {
        let newer = cx.update(|window, cx| shown.update(cx, |view, cx| {
            view.change(startup::KEY, &Flag(true), window, cx);
            *lock(&item.value) = Some(before);
            let newer = saves.save(&saves.begin(before, false));
            view.receive_login(Some(newer.clone()), window, cx);
            assert_eq!(view.facts.at_login, Some(On));
            newer
        }));
        check(&shown, cx, &item, Some(Off), writes, None);
        assert!(saves.take(&newer));
    }
}

#[gpui::test]
fn altered_and_delayed_success_cannot_replace_a_newer_failure(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Off));
    let (shown, cx) = open(cx, desk.clone());
    let saves = desk.login_saves().unwrap();
    let saved = cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(startup::KEY, &Flag(true), window, cx);
        let Some(Edit::Waiting(request)) = &view.login_edit else { panic!() };
        let saved = saves.save(request);
        let mut altered = saved.clone();
        altered.now = Some(Blocked);
        view.receive_login(Some(altered), window, cx);
        assert_eq!(view.facts.at_login, Some(On));
        saved
    }));
    check(&shown, cx, &item, Some(On), &[true], None);
    assert!(!saves.take(&saved));
    *lock(&item.during) = Some(Box::new(|_| Err("denied".into())));
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(false), window, cx)));
    let failed = if cfg!(target_os = "macos") { Word::LoginFailedMac } else { Word::LoginFailed };
    check(&shown, cx, &item, Some(Off), &[true, false], Some(failed));
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.receive_login(Some(saved), window, cx);
    }));
    check(&shown, cx, &item, Some(Off), &[true, false], Some(failed));
}

#[gpui::test]
fn closing_drains_the_registered_request_and_reopening_reads_only_the_item(cx: &mut TestAppContext) {
    let (_home, desk, item) = setup(Some(Off));
    let (shown, first) = open(cx, desk.clone());
    *lock(&item.during) = Some(Box::new(|item| {
        *lock(&item.value) = Some(Blocked);
        Ok(())
    }));
    first.update(move |window, cx| {
        shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(true), window, cx));
        drop(shown);
        window.remove_window();
    });
    first.run_until_parked();
    assert_eq!(item.now(), Some(Blocked));
    *lock(&item.value) = Some(Off);
    let (shown, next) = open(cx, desk.clone());
    check(&shown, next, &item, Some(Off), &[true], None);
    let saves = desk.login_saves().unwrap();
    let newer = next.update(move |window, cx| {
        shown.update(cx, |view, cx| view.change(startup::KEY, &Flag(true), window, cx));
        let newer = saves.begin(Off, false);
        drop(shown);
        window.remove_window();
        newer
    });
    next.run_until_parked();
    assert_eq!(saves.save(&newer).result, LoginOutcome::Unchanged);
    let (shown, last) = open(cx, desk);
    check(&shown, last, &item, Some(Off), &[true], None);
}
