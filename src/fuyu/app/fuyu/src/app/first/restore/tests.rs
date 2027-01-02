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
        pictures: Vec::new(),
        size: 1,
        needs: Vec::new(),
        part_of: None,
        company: Default::default(),
        bundle: None,
        web_window: None,
        native_page: None,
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
    let saved_types = kept.get::<Value>(KEY).unwrap().unwrap();
    assert_eq!(saved_types["runtimes"], json!({
        (guide.list.id("calendar")): "rust",
        (guide.list.id("clipboard-history")): "rust",
        (guide.list.id("snippets")): "node",
    }));
    guide.installed(&guide.list.id("calendar"), |_, _| panic!());
    guide.stage = Stage::Offline;
    guide.save(&kept, &mut saved, None).unwrap();
    assert!(matches!(guide.card(), Welcome::Pending { stage: Stage::Offline, total: 3, .. }));
    let (kept, mut again) = open(home.path(), true);
    again.installed(&again.list.id("snippets"), |_, _| panic!());
    assert_eq!(again.record.pending, BTreeSet::from([again.list.id("clipboard-history")]));
    assert_eq!(again.record.runtimes, BTreeMap::from([(again.list.id("clipboard-history"), PluginRuntime::Rust)]));
    assert_eq!(preview(&again, &kept, &stock), State::Pending);
    again.act(Action::Stop);
    again.save(&kept, &mut None, None).unwrap();
    let (kept, stopped) = open(home.path(), true);
    assert!(stopped.record.pending.is_empty());
    assert!(stopped.record.runtimes.is_empty() && stopped.record.review.is_empty());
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
    assert!(guide.record.runtimes.is_empty());
    guide.save(&kept, &mut None, None).unwrap();
    let (kept, again) = open(home.path(), true);
    assert_eq!(preview(&again, &kept, &stock), shown);
    assert!(again.record.pending.is_empty());
}

fn received(inbox: &mut futures::channel::mpsc::UnboundedReceiver<Input>) -> Answer {
    let Input::Restore(answer) = inbox.try_recv().unwrap() else { panic!() };
    answer
}

#[test]
fn neither_queued_button_can_decide_for_a_different_list_or_runtime() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    kept.set(old::SWITCHES, &json!({"calendar": true})).unwrap();
    let mut stock = shelf(&guide, &[("calendar", PluginRuntime::Rust), ("timer", PluginRuntime::Node)]);
    let a = preview(&guide, &kept, &stock);
    guide.lang = Lang::En;
    let translated = preview(&guide, &kept, &stock);
    guide.lang = Lang::Zh;
    kept.set(old::SWITCHES, &json!({"calendar": true, "@other/clock": true})).unwrap();
    let with_manual = preview(&guide, &kept, &stock);
    kept.set(old::SWITCHES, &json!({"calendar": true})).unwrap();
    stock.items[0].runtime = PluginRuntime::Node;
    let runtime_changed = preview(&guide, &kept, &stock);
    kept.set(old::SWITCHES, &json!({"timer": true})).unwrap();
    let b = preview(&guide, &kept, &stock);
    let (send, mut inbox) = unbounded();
    let send = Arc::new(send);
    let (publish, feed) = channel(Arc::downgrade(&send));
    publish(a);
    let old = feed.borrow().clone();
    old.confirm.as_ref().unwrap()();
    old.skip.as_ref().unwrap()();
    let confirm = received(&mut inbox);
    let skip = received(&mut inbox);
    for fresh in [&translated, &with_manual, &runtime_changed, &b, &State::Complete, &State::Pending] {
        for answer in [confirm.clone(), skip.clone()] {
            assert!(feed.borrow().answer(&guide.record, fresh, answer, 0).is_none());
        }
    }
    publish(b);
    let current = feed.borrow().clone();
    current.skip.unwrap()();
    publish(State::WaitingForMarket);
    let waiting = feed.borrow().clone();
    assert!(waiting.confirm.is_none() && waiting.skip.is_none());
    assert!(waiting.answer(&guide.record, &waiting.state, confirm, 0).is_none());
    assert!(waiting.answer(&guide.record, &waiting.state, skip, 0).is_none());
    let valid = received(&mut inbox);
    assert!(waiting.answer(&guide.record, &waiting.state, valid.clone(), 1).is_none());
    let next = waiting.answer(&guide.record, &waiting.state, valid, 0).unwrap();
    assert_eq!(next.restoration, Decision::Skipped);
    assert!(next.pending.is_empty());
    assert_eq!(guide.record.restoration, Decision::Ask);
}

#[test]
fn two_windows_can_commit_only_the_first_answer_even_after_a_batch_finishes() {
    for confirm_first in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let (kept, mut guide) = open(home.path(), true);
        kept.set(old::SWITCHES, &json!({"calendar": true, "@other/clock": true})).unwrap();
        let stock = shelf(&guide, &[("calendar", PluginRuntime::Node)]);
        let ready = preview(&guide, &kept, &stock);
        let (send, mut inbox) = unbounded();
        let send = Arc::new(send);
        let (publish, feed) = channel(Arc::downgrade(&send));
        let other = feed.clone();
        publish(ready.clone());
        let confirm = feed.borrow().confirm.clone().unwrap();
        let skip = other.borrow().skip.clone().unwrap();
        if confirm_first {
            confirm();
            skip();
        } else {
            skip();
            confirm();
        }
        let decide = |record: &Record, answer| feed.borrow().answer(record, &ready, answer, 0);
        let next = decide(&guide.record, received(&mut inbox)).unwrap();
        let mut saved = None;
        guide.save(&kept, &mut saved, Some(next)).unwrap();
        let expected = if confirm_first { Decision::Confirmed } else { Decision::Skipped };
        assert_eq!(guide.record.restoration, expected);
        assert_eq!(guide.record.pending.len(), usize::from(confirm_first));
        let late = received(&mut inbox);
        assert!(decide(&guide.record, late.clone()).is_none());
        if confirm_first {
            let id = guide.list.id("calendar");
            assert_eq!(guide.record.pending, BTreeSet::from([id.clone()]));
            guide.installed(&id, |_, _| panic!());
            guide.save(&kept, &mut saved, None).unwrap();
        }
        let (_, again) = open(home.path(), true);
        assert!(again.record.pending.is_empty());
        assert_eq!(again.record.restoration, expected);
        assert!(decide(&again.record, late).is_none());
    }
}

#[test]
fn a_storage_error_retires_both_buttons_before_the_same_items_are_offered_again() {
    let home = tempfile::tempdir().unwrap();
    let (kept, guide) = open(home.path(), true);
    kept.set(old::SWITCHES, &json!({"calendar": true})).unwrap();
    let stock = shelf(&guide, &[("calendar", PluginRuntime::Node)]);
    let (send, mut inbox) = unbounded();
    let send = Arc::new(send);
    let (publish, feed) = channel(Arc::downgrade(&send));
    publish(preview(&guide, &kept, &stock));
    let shown = feed.borrow().clone();
    shown.confirm.unwrap()();
    shown.skip.unwrap()();
    publish(State::Storage);
    let fresh = preview(&guide, &kept, &stock);
    assert!(feed.borrow().answer(&guide.record, &fresh, received(&mut inbox), 0).is_none());
    publish(fresh.clone());
    assert!(feed.borrow().answer(&guide.record, &fresh, received(&mut inbox), 0).is_none());
    feed.borrow().confirm.as_ref().unwrap()();
    let new = feed.borrow().answer(&guide.record, &fresh, received(&mut inbox), 0).unwrap();
    assert_eq!(new.pending, BTreeSet::from([guide.list.id("calendar")]));
}

#[test]
fn an_old_confirmation_never_supplies_a_default_runtime_and_only_missing_evidence_is_paused() {
    for partial in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let (kept, guide) = open(home.path(), true);
        let a = guide.list.id("calendar");
        let b = guide.list.id("timer");
        kept.set(old::SWITCHES, &json!({"calendar": true, "timer": true, "clipboard": true})).unwrap();
        let mut old = json!({
            "seen": "0.0.1", "pending": [a, b], "done": [], "total": 2, "restoration": "confirmed"
        });
        if partial {
            old["runtimes"] = json!({(a.clone()): "node"});
        }
        kept.set(KEY, &old).unwrap();
        let (kept, mut again) = open(home.path(), true);
        assert_eq!(again.record.pending.contains(&a), partial);
        assert!(!again.record.pending.contains(&b) && !again.record.done.contains(&b));
        assert_eq!(again.record.review.contains(&a), !partial);
        assert!(again.record.review.contains(&b));
        assert_eq!(preview(&again, &kept, &Shelf::default()), State::WaitingForMarket);
        let stock = shelf(&again, &[
            ("calendar", PluginRuntime::Node), ("timer", PluginRuntime::Rust), ("snippets", PluginRuntime::Node),
        ]);
        let shown = preview(&again, &kept, &stock);
        let State::Ready(plan) = &shown else { panic!() };
        assert_eq!(plan.items.iter().map(|item| item.id.clone()).collect::<BTreeSet<_>>(), again.record.review);
        assert_eq!(plan.items.last().unwrap().runtime, PluginRuntime::Rust);
        again.act(Action::Retry);
        assert!(!again.record.pending.contains(&b));
        let decision = again.record.answer(&shown, reply(&shown, true));
        again.save(&kept, &mut None, decision).unwrap();
        let (_, approved) = open(home.path(), true);
        assert_eq!(approved.record.runtimes, BTreeMap::from([(a, PluginRuntime::Node), (b, PluginRuntime::Rust)]));
        assert!(approved.record.review.is_empty());
    }
}

#[test]
fn changing_back_after_restart_still_requires_a_new_click_and_never_revives_a_finished_item() {
    for (before, after) in [(PluginRuntime::Rust, PluginRuntime::Node), (PluginRuntime::Node, PluginRuntime::Rust)] {
        let home = tempfile::tempdir().unwrap();
        let (kept, mut guide) = open(home.path(), true);
        let a = guide.list.id("calendar");
        let b = guide.list.id("timer");
        kept.set(old::SWITCHES, &json!({"calendar": true, "timer": true})).unwrap();
        let mut stock = shelf(&guide, &[("calendar", PluginRuntime::Rust), ("timer", before)]);
        let (send, mut inbox) = unbounded();
        let send = Arc::new(send);
        let (publish, feed) = channel(Arc::downgrade(&send));
        publish(preview(&guide, &kept, &stock));
        let initial = feed.borrow().clone();
        initial.confirm.as_ref().unwrap()();
        let yes = initial.answer(&guide.record, &initial.state, received(&mut inbox), 0);
        guide.save(&kept, &mut None, yes).unwrap();
        publish(State::Pending);
        guide.installed(&a, |_, _| panic!());
        stock.items[1].runtime = after;
        guide.record.pause(b.clone());
        assert_eq!(guide.wanted(&kept, true, true), Err(State::Pending));
        guide.save(&kept, &mut None, None).unwrap();
        let changed = preview(&guide, &kept, &stock);
        let State::Ready(plan) = &changed else { panic!() };
        assert_eq!(plan.items.len(), 1);
        assert_eq!((&plan.items[0].id, plan.items[0].runtime), (&b, after));
        publish(changed);
        let previous = feed.borrow().clone();
        stock.items[1].runtime = before;
        let (kept, mut again) = open(home.path(), true);
        assert!(again.record.pending.is_empty() && again.record.runtimes.is_empty());
        assert_eq!(again.record.done, BTreeSet::from([a]));
        assert_eq!(again.record.review, BTreeSet::from([b.clone()]));
        let fresh = preview(&again, &kept, &stock);
        publish(fresh.clone());
        for old in [initial, previous] {
            for button in [old.confirm, old.skip] {
                button.unwrap()();
                assert!(feed.borrow().answer(&again.record, &fresh, received(&mut inbox), 0).is_none());
            }
        }
        again.act(Action::Guide);
        again.act(Action::Skip);
        assert!(!again.record.pending.contains(&b));
        again.save(&kept, &mut None, None).unwrap();
        let (kept, mut welcome) = open(home.path(), true);
        assert_eq!(welcome.record.pending, again.record.pending);
        for id in welcome.record.pending.clone() {
            welcome.installed(&id, |_, _| {});
        }
        let offer = preview(&welcome, &kept, &stock);
        let approved = welcome.record.answer(&offer, reply(&offer, true)).unwrap();
        assert_eq!(approved.runtimes, BTreeMap::from([(b.clone(), before)]));
        assert!(!approved.defaults);
        assert_eq!(approved.total, 1);
        let skip = welcome.record.answer(&offer, reply(&offer, false));
        welcome.save(&kept, &mut None, skip).unwrap();
        let (kept, skipped) = open(home.path(), true);
        assert!(skipped.record.pending.is_empty() && skipped.record.review.is_empty());
        assert!(!skipped.record.done.contains(&b));
        assert_eq!(preview(&skipped, &kept, &stock), State::Skipped);
    }
}

#[test]
fn a_local_install_or_stop_retires_paused_items_even_while_another_download_is_offline() {
    for stop in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let (kept, mut guide) = open(home.path(), true);
        kept.set(old::SWITCHES, &json!({"calendar": true, "timer": true})).unwrap();
        let stock = shelf(&guide, &[("calendar", PluginRuntime::Rust), ("timer", PluginRuntime::Node)]);
        let shown = preview(&guide, &kept, &stock);
        let yes = guide.record.answer(&shown, reply(&shown, true));
        guide.save(&kept, &mut None, yes).unwrap();
        let a = guide.list.id("calendar");
        let b = guide.list.id("timer");
        guide.record.pause(b.clone());
        guide.stage = Stage::Offline;
        assert!(matches!(guide.card(), Welcome::Pending { stage: Stage::Offline, total: 1, .. }));
        assert!(matches!(preview(&guide, &kept, &stock), State::Ready(plan) if plan.items[0].id == b));
        if stop {
            guide.act(Action::Stop);
        } else {
            guide.installed(&b, |_, _| panic!());
            guide.record.pause(b.clone());
            assert_eq!(guide.record.pending, BTreeSet::from([a.clone()]));
            guide.installed(&a, |_, _| panic!());
        }
        guide.save(&kept, &mut None, None).unwrap();
        let (kept, again) = open(home.path(), true);
        assert!(again.record.pending.is_empty() && again.record.review.is_empty() && again.record.runtimes.is_empty());
        assert_eq!(preview(&again, &kept, &stock), if stop { State::Skipped } else { State::Complete });
    }
}

#[test]
fn inconsistent_or_unreadable_runtime_evidence_is_not_overwritten() {
    let home = tempfile::tempdir().unwrap();
    let (kept, guide) = open(home.path(), true);
    let id = guide.list.id("calendar");
    for runtimes in [json!({(id.clone()): "other"}), json!({(guide.list.id("timer")): "rust"}), Value::Null] {
        let bad = json!({
            "seen": "0.0.1", "pending": [id], "done": [], "total": 1,
            "restoration": "confirmed", "runtimes": runtimes,
        });
        kept.set(KEY, &bad).unwrap();
        assert!(Guide::load(&kept, true, Lang::Zh).is_err());
        assert_eq!(kept.get::<Value>(KEY).unwrap(), Some(bad));
    }
}

#[test]
fn an_offline_batch_keeps_the_same_type_and_holds_a_change_through_a_failed_second_save() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    kept.set(old::SWITCHES, &json!({"calendar": true, "timer": true})).unwrap();
    let a = guide.list.id("calendar");
    let b = guide.list.id("timer");
    let mut stock = shelf(&guide, &[("calendar", PluginRuntime::Node), ("timer", PluginRuntime::Rust)]);
    let shown = preview(&guide, &kept, &stock);
    let yes = guide.record.answer(&shown, reply(&shown, true));
    let mut saved = None;
    guide.save(&kept, &mut saved, yes).unwrap();
    guide.stage = Stage::Offline;
    stock.items[0].title.zh = "新名字".into();
    stock.items[0].version = "2.0.0".into();
    stock.items[1].runtime = PluginRuntime::Node;
    stock.state = Stock::TooOld;
    guide.record.pause_changed(&stock);
    assert_eq!(guide.record.pending.len(), 2);
    stock.state = Stock::Ready;
    guide.record.pause_changed(&stock);
    guide.save(&kept, &mut saved, None).unwrap();
    assert_eq!(guide.record.runtimes, BTreeMap::from([(a.clone(), PluginRuntime::Node)]));
    assert_eq!(guide.record.review, BTreeSet::from([b.clone()]));
    let fresh = preview(&guide, &kept, &stock);
    let yes = guide.record.answer(&fresh, reply(&fresh, true));
    let blocked = home.path().join("blocked");
    std::fs::create_dir(&blocked).unwrap();
    assert!(guide.save(&Preferences::open(blocked).0, &mut saved, yes).is_err());
    assert_eq!(guide.record.pending, BTreeSet::from([a.clone()]));
    assert_eq!(guide.stage, Stage::Offline);
    let (kept, mut again) = open(home.path(), true);
    assert_eq!(preview(&again, &kept, &stock), fresh);
    again.retire_removed(|id| id == a);
    assert!(again.record.pending.is_empty() && again.record.runtimes.is_empty());
    assert_eq!(again.record.review, BTreeSet::from([b.clone()]));
    let fresh = preview(&again, &kept, &stock);
    let yes = again.record.answer(&fresh, reply(&fresh, true));
    again.save(&kept, &mut None, yes).unwrap();
    let (kept, mut approved) = open(home.path(), true);
    assert_eq!(approved.record.runtimes, BTreeMap::from([(b.clone(), PluginRuntime::Node)]));
    approved.record.pause(b.clone());
    approved.retire_removed(|id| id == b);
    approved.save(&kept, &mut None, None).unwrap();
    let (kept, finished) = open(home.path(), true);
    assert_eq!(preview(&finished, &kept, &stock), State::Complete);
    assert!(finished.record.review.is_empty() && finished.record.runtimes.is_empty());
    assert_eq!(finished.record.done, BTreeSet::from([a, b]));
}

#[test]
fn local_api_switch_restores_with_localized_label_and_is_not_enabled_by_default() {
    let home = tempfile::tempdir().unwrap();
    let (kept, mut guide) = open(home.path(), true);
    let stock = shelf(&guide, &[("local-api", PluginRuntime::Rust), ("timer", PluginRuntime::Rust)]);

    kept.set(old::SWITCHES, &json!({"timer": true})).unwrap();
    let State::Ready(without_api) = preview(&guide, &kept, &stock) else { panic!() };
    assert_eq!(without_api.manual, 0);
    assert_eq!(without_api.items.len(), 1);
    assert_eq!(without_api.items[0].id, guide.list.id("timer"));

    kept.set(old::SWITCHES, &json!({"local-api": true})).unwrap();
    let State::Ready(zh_plan) = preview(&guide, &kept, &stock) else { panic!() };
    assert_eq!(zh_plan.manual, 0);
    assert_eq!(zh_plan.items.len(), 1);
    assert_eq!(zh_plan.items[0].id, guide.list.id("local-api"));
    assert_eq!(zh_plan.items[0].label, "本机接口");

    guide.lang = Lang::En;
    let State::Ready(en_plan) = preview(&guide, &kept, &stock) else { panic!() };
    assert_eq!(en_plan.manual, 0);
    assert_eq!(en_plan.items.len(), 1);
    assert_eq!(en_plan.items[0].label, "Local API");
}
