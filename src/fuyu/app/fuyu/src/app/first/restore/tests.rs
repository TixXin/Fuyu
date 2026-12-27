use std::path::Path;

use app_market::market::Item as Listing;
use futures::channel::mpsc::unbounded;
use serde_json::json;

use super::*;
use super::super::{Action, KEY, Lang, Stage, Welcome};

fn open(home: &Path, returning: bool) -> (Preferences, Guide) {
    let (kept, trouble) = Preferences::open(home.join("settings.json"));
    assert_eq!(trouble, None);
    let guide = Guide::load(&kept, returning, Lang::Zh).unwrap();
    (kept, guide)
}

fn shelf(guide: &Guide, names: &[(&str, PluginRuntime)]) -> Shelf {
    let items = names.iter().map(|&(name, runtime)| Listing {
        id: guide.list.id(name),
        runtime,
        title: Default::default(),
        summary: Default::default(),
        icon: String::new(),
        publisher: String::new(),
        official: true,
        categories: Vec::new(),
        version: "1.0.0".to_owned(),
        notes: Default::default(),
        size: 1,
        installed: None,
        can_update: false,
        moved: None,
        beta: false,
        has_beta: false,
        doing: None,
        stuck: None,
        retrying: false,
        node: None,
    }).collect();
    Shelf { state: Stock::Ready, items, ..Shelf::default() }
}

fn preview(guide: &Guide, kept: &Preferences, shelf: &Shelf) -> State {
    match guide.wanted(kept, true, false) {
        Ok(ids) => guide.suggest(ids, shelf, |_| false),
        Err(state) => state,
    }
}

fn reply(state: &State, confirm: bool) -> Answer {
    let (send, mut inbox) = unbounded();
    let send = Arc::new(send);
    let (publish, feed) = channel(Arc::downgrade(&send));
    publish(state.clone());
    assert!(inbox.try_recv().is_err());
    let notice = feed.borrow().clone();
    assert_eq!(notice.confirm.is_some(), matches!(state, State::Ready(plan) if !plan.items.is_empty()));
    let action = if confirm { notice.confirm } else { notice.skip };
    action.unwrap()();
    let Input::Restore(answer) = inbox.try_recv().unwrap() else { panic!() };
    answer
}

#[test]
fn no_saved_choices_or_only_development_data_never_suggests_defaults() {
    for returning in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let (kept, guide) = open(home.path(), returning);
        assert_eq!(guide.wanted(&kept, true, false), Err(State::Missing));
        kept.set(old::SWITCHES, &json!({})).unwrap();
        assert_eq!(guide.wanted(&kept, true, false), Err(State::Missing));
        kept.set(old::SWITCHES, &json!({"clipboard": true})).unwrap();
        assert_eq!(guide.wanted(&kept, false, false), Err(State::Missing));
        let damaged = json!({"clipboard": true, "timer": "yes"});
        kept.set(old::SWITCHES, &damaged).unwrap();
        assert_eq!(guide.wanted(&kept, true, false), Err(State::Damaged));
        assert_eq!(kept.get::<Value>(old::SWITCHES).unwrap(), Some(damaged));
        assert!(guide.record.pending.is_empty());
    }
}

#[test]
fn a_batch_saved_before_restoration_has_priority_and_its_completed_items_are_not_suggested() {
    let home = tempfile::tempdir().unwrap();
    let (kept, guide) = open(home.path(), true);
    let timer = guide.list.id("timer");
    kept.set(KEY, &json!({
        "seen": "0.0.1", "pending": [timer], "done": [guide.list.id("calendar")], "total": 2,
    })).unwrap();
    kept.set(old::SWITCHES, &json!({"timer": true, "calendar": true, "todos": true})).unwrap();
    let (kept, mut again) = open(home.path(), true);
    assert_eq!(again.wanted(&kept, true, false), Err(State::Pending));
    assert_eq!(again.record.pending, BTreeSet::from([timer.clone()]));
    again.installed(&timer, |_, _| panic!());
    assert_eq!(again.wanted(&kept, true, true), Err(State::Pending));
    assert_eq!(again.wanted(&kept, true, false).unwrap(), BTreeSet::from([
        guide.list.id("notes"), guide.list.id("todos"),
    ]));
}

#[test]
fn explicit_switches_split_and_merge_once_without_recommending_implicit_defaults() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    let old = json!({
        "clipboard": true, "system-levels": true, "caps-lock": true, "device-use": false,
        "timer": false, "todos": false, "messages": false, "app-notices": true,
        (guide.list.id("snippets")): true, (guide.list.id("calendar")): true,
        "@other/calendar": true, "@other/quiet": false, "unknown-old-switch": true
    });
    kept.set(old::SWITCHES, &old).unwrap();
    let items = [
        ("clipboard-history", PluginRuntime::Rust), ("snippets", PluginRuntime::Node),
        ("calendar", PluginRuntime::Node), ("system-indicators", PluginRuntime::Rust),
        ("messages", PluginRuntime::Rust), ("mail", PluginRuntime::Rust),
        ("timer", PluginRuntime::Rust), ("todos", PluginRuntime::Rust), ("music", PluginRuntime::Rust),
    ];
    let same = ["同名".to_owned(), "Same".to_owned()];
    for name in ["calendar", "snippets"] {
        guide.list.names.insert(name.to_owned(), same.clone());
    }
    let stock = shelf(&guide, &items);
    let State::Ready(plan) = preview(&guide, &kept, &stock) else { panic!() };
    let shown: Vec<_> = plan.items.iter().map(|item| (item.id.clone(), item.runtime)).collect();
    assert_eq!(shown, [
        (guide.list.id("calendar"), PluginRuntime::Node),
        (guide.list.id("clipboard-history"), PluginRuntime::Rust),
        (guide.list.id("messages"), PluginRuntime::Rust),
        (guide.list.id("snippets"), PluginRuntime::Node),
        (guide.list.id("system-indicators"), PluginRuntime::Rust),
    ]);
    assert_eq!(plan.manual, 2);
    assert_eq!(plan.items.iter().filter(|item| item.label == "同名").count(), 2);
    assert_eq!(kept.get::<Value>(old::SWITCHES).unwrap(), Some(old));
    assert!(guide.record.pending.is_empty());
}

#[test]
fn only_compatible_official_items_never_installed_or_finished_can_be_confirmed() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    kept.set(old::SWITCHES, &json!({
        "clipboard": true, "todos": true, "screenshot": true, "calendar": true, "@other/todos": true
    })).unwrap();
    guide.record.done.insert(guide.list.id("notes"));
    let mut stock = shelf(&guide, &[
        ("todos", PluginRuntime::Node), ("notes", PluginRuntime::Rust),
        ("clipboard-history", PluginRuntime::Rust), ("snippets", PluginRuntime::Node),
        ("screenshot", PluginRuntime::Rust), ("calendar", PluginRuntime::Rust),
    ]);
    stock.items[0].installed = Some("1.0.0".to_owned());
    stock.items[4].official = false;
    let removed = guide.list.id("snippets");
    let off = guide.list.id("clipboard-history");
    let ids = guide.wanted(&kept, true, false).unwrap();
    let result = guide.suggest(ids, &stock, |id| id == removed || id == off);
    let State::Ready(plan) = &result else { panic!() };
    assert_eq!(plan.manual, 1);
    let next = guide.record.answer(&result, reply(&result, true)).unwrap();
    assert_eq!(next.pending, BTreeSet::from([guide.list.id("calendar")]));
    assert!(!next.defaults);
    assert_eq!(next.total, 1);
    assert!(guide.record.pending.is_empty());
}

#[test]
fn an_unknown_publisher_only_gives_a_count_and_skipping_preserves_the_switches() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    let flags = json!({"@someone/timer": true, (guide.list.id("unlisted")): true});
    kept.set(old::SWITCHES, &flags).unwrap();
    let stock = shelf(&guide, &[("timer", PluginRuntime::Rust)]);
    let shown = preview(&guide, &kept, &stock);
    let State::Ready(plan) = &shown else { panic!() };
    assert!(plan.items.is_empty());
    assert_eq!(plan.manual, 2);
    assert!(guide.record.answer(&shown, Answer::Confirm(Arc::clone(plan))).is_none());
    let skip = guide.record.answer(&shown, reply(&shown, false));
    guide.save(&kept, &mut None, skip).unwrap();
    let (kept, again) = open(home.path(), true);
    assert_eq!(preview(&again, &kept, &stock), State::Skipped);
    assert!(again.record.pending.is_empty());
    assert_eq!(kept.get::<Value>(old::SWITCHES).unwrap(), Some(flags));
}

#[test]
fn an_old_button_cannot_approve_a_different_runtime_or_replace_a_batch() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    kept.set(old::SWITCHES, &json!({"calendar": true})).unwrap();
    let mut stock = shelf(&guide, &[("calendar", PluginRuntime::Rust)]);
    let shown = preview(&guide, &kept, &stock);
    stock.items[0].runtime = PluginRuntime::Node;
    let fresh = preview(&guide, &kept, &stock);
    assert!(guide.record.answer(&fresh, reply(&shown, true)).is_none());
    for state in [State::Safe, State::Storage, State::WaitingForMarket, State::Damaged, State::Missing] {
        assert!(guide.record.answer(&state, reply(&shown, true)).is_none());
    }
    stock.state = Stock::TooOld;
    assert_eq!(preview(&guide, &kept, &stock), State::WaitingForMarket);
    let previous = BTreeSet::from([guide.list.id("timer")]);
    guide.record.begin(previous.clone(), true);
    assert_eq!(preview(&guide, &kept, &stock), State::Pending);
    assert!(guide.record.answer(&fresh, reply(&fresh, true)).is_none());
    assert!(guide.record.answer(&fresh, reply(&fresh, false)).is_none());
    assert_eq!(guide.record.pending, previous);
    assert!(guide.record.defaults);
}

#[test]
fn installing_from_a_file_or_changing_the_old_list_invalidates_a_preview_before_confirmation() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    kept.set(old::SWITCHES, &json!({"clipboard": true})).unwrap();
    let stock = shelf(&guide, &[
        ("clipboard-history", PluginRuntime::Rust), ("snippets", PluginRuntime::Node), ("timer", PluginRuntime::Rust),
    ]);
    let shown = preview(&guide, &kept, &stock);
    guide.installed(&guide.list.id("snippets"), |_, _| panic!());
    let fresh = preview(&guide, &kept, &stock);
    assert!(guide.record.answer(&fresh, reply(&shown, true)).is_none());
    let next = guide.record.answer(&fresh, reply(&fresh, true)).unwrap();
    assert_eq!(next.pending, BTreeSet::from([guide.list.id("clipboard-history")]));
    kept.set(old::SWITCHES, &json!({"timer": true})).unwrap();
    assert!(guide.record.answer(&preview(&guide, &kept, &stock), reply(&fresh, true)).is_none());
    assert!(guide.record.pending.is_empty());
}

#[test]
fn skipping_still_dismisses_the_offer_if_the_catalog_changes_during_the_click() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    kept.set(old::SWITCHES, &json!({"calendar": true})).unwrap();
    let stock = shelf(&guide, &[("calendar", PluginRuntime::Rust)]);
    let shown = preview(&guide, &kept, &stock);
    let waiting = preview(&guide, &kept, &Shelf::default());
    let skip = guide.record.answer(&waiting, reply(&shown, false));
    guide.save(&kept, &mut None, skip).unwrap();
    let (kept, again) = open(home.path(), true);
    assert!(again.record.pending.is_empty());
    assert_eq!(preview(&again, &kept, &stock), State::Skipped);
}

#[test]
fn after_confirm_restart_and_local_install_only_the_outstanding_items_resume_and_stop_is_final() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    let flags = json!({"clipboard": true, "calendar": true});
    kept.set(old::SWITCHES, &flags).unwrap();
    let stock = shelf(&guide, &[
        ("calendar", PluginRuntime::Rust), ("clipboard-history", PluginRuntime::Rust), ("snippets", PluginRuntime::Node),
    ]);
    let shown = preview(&guide, &kept, &stock);
    let decision = guide.record.answer(&shown, reply(&shown, true));
    let mut saved = None;
    guide.save(&kept, &mut saved, decision).unwrap();
    guide.installed(&guide.list.id("calendar"), |_, _| panic!());
    guide.stage = Stage::Offline;
    guide.save(&kept, &mut saved, None).unwrap();
    assert!(matches!(guide.card(), Welcome::Pending { stage: Stage::Offline, total: 3, .. }));
    let (kept, mut again) = open(home.path(), true);
    again.installed(&again.list.id("snippets"), |_, _| panic!());
    assert_eq!(again.record.pending, BTreeSet::from([again.list.id("clipboard-history")]));
    assert_eq!(preview(&again, &kept, &stock), State::Pending);
    again.act(Action::Stop);
    again.save(&kept, &mut None, None).unwrap();
    let (kept, stopped) = open(home.path(), true);
    assert!(stopped.record.pending.is_empty());
    assert_eq!(preview(&stopped, &kept, &stock), State::Skipped);
    assert_eq!(kept.get::<Value>(old::SWITCHES).unwrap(), Some(flags));
}

#[test]
fn a_failed_save_does_not_leave_a_live_queue_or_silently_retry_the_confirmation() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    kept.set(old::SWITCHES, &json!({"calendar": true})).unwrap();
    let stock = shelf(&guide, &[("calendar", PluginRuntime::Node)]);
    let shown = preview(&guide, &kept, &stock);
    let decision = guide.record.answer(&shown, reply(&shown, true));
    let blocked = home.path().join("blocked");
    std::fs::create_dir(&blocked).unwrap();
    let unwritable = Preferences::open(blocked).0;
    assert!(guide.save(&unwritable, &mut None, decision).is_err());
    assert!(guide.record.pending.is_empty());
    guide.save(&kept, &mut None, None).unwrap();
    let (kept, again) = open(home.path(), true);
    assert_eq!(preview(&again, &kept, &stock), shown);
    assert!(again.record.pending.is_empty());
}
