use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Lang, Spec, Theme, form::Value, install};
use app_shell_core::{
    board::layout::Setting,
    desktop::{cards::Card, frame::Frame, ground::Home, settings::Saved},
};
use fuyu_api::PluginRuntime;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value as Json, json};

use crate::{
    Desk, SettingsWindow, Source, Target, Word,
    pages::DESKTOP,
    tests::{
        lock,
        source::{Said, Told, facts, offer},
    },
};

const SECOND: &str = "desktop/click_through/2";
const CLOCKS: &str = "desktop/card/first#clock";
const LOCK: &str = "desktop/locked";

fn city(card: &mut Card, name: &str) {
    card.settings.insert("city".into(), Setting::Text(name.into()));
    card.revision += 1;
}

fn pair() -> Saved {
    let mut saved = Saved::default();
    saved.settings.on = true;
    for (left, name) in [(16.0, "Paris"), (256.0, "Rome")] {
        let frame = Frame::new(left, 32.0, 208.0, 144.0);
        saved.cards.add("first", "clock", Home::default(), frame).unwrap();
        let card = saved.cards.items.last_mut().unwrap();
        city(card, name);
        card.click_through = true;
    }
    saved
}

fn source() -> Arc<Told> {
    let told = Arc::new(Told::default());
    let mut known = facts();
    known.widgets = vec![offer("first#clock"), offer("first#other")];
    *lock(&told.facts) = known;
    *lock(&told.desktop) = pair();
    told
}

fn open(
    cx: &mut TestAppContext,
    source: Arc<dyn Source>,
    lang: Lang,
) -> (Entity<SettingsWindow>, &mut VisualTestContext) {
    let spec = Spec { lang, ..Spec::default() };
    cx.update(|cx| install(Theme::new(&spec), cx));
    let (shown, cx) = cx.add_window_view(|window, cx| {
        SettingsWindow::new(source, Target::Page(DESKTOP), window, cx)
    });
    cx.run_until_parked();
    (shown, cx)
}

fn check(
    cx: &mut VisualTestContext,
    shown: &Entity<SettingsWindow>,
    expected: &Saved,
    problem: Option<Word>,
) {
    cx.run_until_parked();
    shown.read_with(cx, |view, _| {
        assert_eq!(&view.desktop, expected);
        match problem {
            Some(word) => assert!(view.problem.as_ref().unwrap().starts_with(word.text(view.lang))),
            None => assert_eq!(view.problem, None),
        }
    });
}

#[gpui::test]
fn switching_b_keeps_both_cities_the_move_and_the_new_order_on_disk(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("settings.json");
    let kept = Preferences::open(path.clone()).0;
    let mut saved = pair();
    kept.set("desktop", &saved).unwrap();
    let (shown, cx) = open(cx, Arc::new(Desk::new(kept.clone())), Lang::En);
    city(&mut saved.cards.items[0], "Oslo");
    city(&mut saved.cards.items[1], "Tokyo");
    saved.cards.items[0].home.key = "-1920,0:1920x1080".into();
    saved.cards.items[0].frame.left = 384.5;
    saved.cards.items.reverse();
    let mut raw = json!(saved);
    raw["future"] = json!(7);
    raw["items"][0]["future"] = json!(true);
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(SECOND, &Value::Flag(false), window, cx));
        kept.set("desktop", &raw).unwrap();
    });
    saved.cards.set_click_through("2", false);
    check(cx, &shown, &saved, None);
    raw["items"][0].as_object_mut().unwrap().remove("click_through");
    assert_eq!(Preferences::open(path).0.get::<Json>("desktop").unwrap(), Some(raw));
}

#[gpui::test]
fn deleting_b_beats_a_late_switch_but_not_a_queued_lock(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::Zh);
    let mut saved = pair();
    saved.cards.remove("2");
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(SECOND, &Value::Flag(false), window, cx);
        *lock(&told.desktop) = saved.clone();
        view.change(LOCK, &Value::Flag(true), window, cx);
    }));
    saved.settings.locked = true;
    check(cx, &shown, &saved, Some(Word::NotSaved));
    assert_eq!(told.desktop().0, saved);
    assert_eq!(told.take(), [Said::Desktop(saved)]);
}

#[gpui::test]
fn an_old_switch_cannot_follow_a_replacement_clock(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    let mut new_id = pair();
    new_id.cards.remove("2");
    new_id.cards.add("first", "clock", Home::default(), Frame::default()).unwrap();
    new_id.cards.set_click_through("3", true);
    let mut other_owner = pair();
    other_owner.cards.items[1].plugin = "second".into();
    let mut other_widget = pair();
    other_widget.cards.items[1].widget = "other".into();
    let mut restarted = pair();
    restarted.cards.items[1].revision = 0;
    restarted.cards.items[1].settings.clear();
    let mut reused = pair();
    reused.cards.items[1].settings.clear();
    for replacement in [new_id, other_owner, other_widget, restarted, reused] {
        *lock(&told.desktop) = pair();
        cx.update(|window, cx| shown.update(cx, |view, cx| view.reload(window, cx)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            shown.update(cx, |view, cx| view.change(SECOND, &Value::Flag(false), window, cx));
            *lock(&told.desktop) = replacement.clone();
        });
        check(cx, &shown, &replacement, Some(Word::NotSaved));
        assert_eq!(told.desktop().0, replacement);
        assert!(told.take().is_empty());
    }
}

#[gpui::test]
fn a_reinstalled_provider_with_the_same_name_requires_a_new_action(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(SECOND, &Value::Flag(false), window, cx));
        lock(&told.facts).cards[0].version = "2.0.0".into();
    });
    check(cx, &shown, &pair(), Some(Word::NotSaved));
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(CLOCKS, &Value::Flag(false), window, cx));
        lock(&told.facts).cards[0].runtime = PluginRuntime::Node;
    });
    check(cx, &shown, &pair(), Some(Word::NotSaved));
    assert!(told.take().is_empty());
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(SECOND, &Value::Flag(false), window, cx));
    });
    let mut saved = pair();
    saved.cards.set_click_through("2", false);
    check(cx, &shown, &saved, None);
    assert_eq!(told.desktop().0, saved);
}

#[gpui::test]
fn a_withdrawn_widget_cannot_be_added_but_its_old_copies_still_have_switches(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| {
            view.change("desktop/card/first#other", &Value::Flag(true), window, cx);
        });
        lock(&told.facts).widgets = vec![offer("second#other")];
    });
    check(cx, &shown, &pair(), Some(Word::NotSaved));
    assert!(told.take().is_empty());
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(SECOND, &Value::Flag(false), window, cx));
    });
    let mut saved = pair();
    saved.cards.set_click_through("2", false);
    check(cx, &shown, &saved, None);
    assert_eq!(told.desktop().0, saved);
}

#[gpui::test]
fn removing_the_group_only_removes_unchanged_copies_seen_by_the_user(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::Zh);
    let mut saved = pair();
    city(&mut saved.cards.items[1], "Oslo");
    saved.cards.add("first", "clock", Home::default(), Frame::default()).unwrap();
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(CLOCKS, &Value::Flag(false), window, cx));
        *lock(&told.desktop) = saved.clone();
    });
    saved.cards.remove("1");
    check(cx, &shown, &saved, Some(Word::NotSaved));
    assert_eq!(told.desktop().0, saved);
    assert_eq!(told.take(), [Said::Desktop(saved)]);
    shown.read_with(cx, |view, _| assert!(view.problem.as_ref().unwrap().contains("冲突")));
}

#[gpui::test]
fn a_new_copy_keeps_the_group_on_even_if_all_old_copies_were_removed(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    let mut saved = pair();
    saved.cards.add("first", "clock", Home::default(), Frame::default()).unwrap();
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(CLOCKS, &Value::Flag(false), window, cx));
        *lock(&told.desktop) = saved.clone();
    });
    saved.cards.remove("1");
    saved.cards.remove("2");
    check(cx, &shown, &saved, Some(Word::NotSaved));
    assert_eq!(told.desktop().0, saved);
    shown.read_with(cx, |view, _| assert!(view.problem.as_ref().unwrap().contains("Conflicting")));
}

#[gpui::test]
fn an_unchanged_switch_rereads_without_a_notification_or_another_write(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    let mut saved = pair();
    saved.cards.set_click_through("2", false);
    saved.cards.items[0].frame.top = 128.0;
    *lock(&told.desktop) = saved.clone();
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(SECOND, &Value::Flag(false), window, cx));
    });
    check(cx, &shown, &saved, None);
    assert!(told.take().is_empty());
}

#[gpui::test]
fn a_reload_between_two_clicks_cannot_undo_the_second_one(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(SECOND, &Value::Flag(false), window, cx);
        view.reload(window, cx);
        view.change(SECOND, &Value::Flag(true), window, cx);
        assert!(view.desktop.cards.get("2").unwrap().click_through);
    }));
    check(cx, &shown, &pair(), None);
    let mut off = pair();
    off.cards.set_click_through("2", false);
    assert_eq!(told.take(), [Said::Desktop(off), Said::Desktop(pair())]);
    assert_eq!(told.desktop().0, pair());
}

#[gpui::test]
fn a_failed_add_never_gives_the_next_switch_someone_elses_card(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    let mut saved = pair();
    saved.cards.add("first", "other", Home::default(), Frame::default()).unwrap();
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change("desktop/card/first#other", &Value::Flag(true), window, cx);
        view.change("desktop/click_through/3", &Value::Flag(true), window, cx);
        *lock(&told.desktop) = saved.clone();
    }));
    check(cx, &shown, &saved, Some(Word::NotSaved));
    assert!(told.take().is_empty());
    assert_eq!(told.desktop().0, saved);
}

#[gpui::test]
fn a_new_card_and_its_immediate_switch_skip_an_already_taken_number(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    let mut saved = pair();
    saved.cards.add("first", "clock", Home::default(), Frame::default()).unwrap();
    *lock(&told.desktop) = saved.clone();
    cx.update(|window, cx| shown.update(cx, |view, cx| {
        view.change("desktop/card/first#other", &Value::Flag(true), window, cx);
        view.change("desktop/click_through/4", &Value::Flag(true), window, cx);
    }));
    saved.cards.add("first", "other", Home::default(), Frame::default()).unwrap();
    saved.cards.set_click_through("4", true);
    check(cx, &shown, &saved, None);
    assert_eq!(told.desktop().0, saved);
}

#[gpui::test]
fn an_unreadable_original_must_be_reloaded_even_if_the_data_was_repaired(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set("desktop", &json!({"locked":"invalid"})).unwrap();
    let desk = Arc::new(Desk::new(kept.clone()));
    assert!(desk.desktop().1.is_some());
    let (shown, cx) = open(cx, desk.clone(), Lang::En);
    kept.set("desktop", &pair()).unwrap();
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(LOCK, &Value::Flag(true), window, cx)));
    check(cx, &shown, &pair(), Some(Word::NotSaved));
    assert_eq!(desk.desktop().0, pair());
    let mut bad = json!(pair());
    bad["items"][0]["click_through"] = json!("invalid");
    kept.set("desktop", &bad).unwrap();
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(LOCK, &Value::Flag(true), window, cx)));
    cx.run_until_parked();
    assert_eq!(kept.get::<Json>("desktop").unwrap(), Some(bad));
    shown.read_with(cx, |view, _| assert!(view.problem.is_some() && !view.desktop.settings.locked));
}

#[gpui::test]
fn failed_and_unavailable_edits_restore_the_stored_value_without_replacement(cx: &mut TestAppContext) {
    let told = Arc::new(Told::default());
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change("desktop/on", &Value::Flag(true), window, cx)));
    check(cx, &shown, &Saved::default(), Some(Word::NotSaved));
    assert!(told.take().is_empty());
    lock(&told.facts).widgets.push(offer("first#clock"));
    *lock(&told.refuses) = true;
    cx.update(|window, cx| shown.update(cx, |view, cx| view.change(LOCK, &Value::Flag(true), window, cx)));
    check(cx, &shown, &Saved::default(), Some(Word::NotSaved));
    shown.read_with(cx, |view, _| assert!(view.problem.as_ref().unwrap().contains("disk full")));
    assert_eq!(told.desktop().0, Saved::default());
    assert!(told.take().is_empty());
}

#[gpui::test]
fn closing_the_window_drains_both_actions_against_the_latest_desktop(cx: &mut TestAppContext) {
    let told = source();
    let (shown, cx) = open(cx, told.clone(), Lang::En);
    let mut saved = pair();
    city(&mut saved.cards.items[0], "Oslo");
    let latest = saved.clone();
    let other = told.clone();
    cx.update(move |window, cx| {
        shown.update(cx, |view, cx| {
            view.change(SECOND, &Value::Flag(false), window, cx);
            view.change(LOCK, &Value::Flag(true), window, cx);
        });
        *lock(&other.desktop) = latest;
        window.remove_window();
    });
    cx.run_until_parked();
    saved.cards.set_click_through("2", false);
    let switched = saved.clone();
    saved.settings.locked = true;
    assert_eq!(told.desktop().0, saved);
    assert_eq!(told.take(), [Said::Desktop(switched), Said::Desktop(saved)]);
}
