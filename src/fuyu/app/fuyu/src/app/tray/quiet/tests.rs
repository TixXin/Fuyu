use std::{fs, sync::{Barrier, Mutex, mpsc}};

use app_shell_settings::BehaviorError::{Conflict, InvalidData, WriteFailed};
use app_shell_ui::tray::TrayHost;
use futures::channel::mpsc::unbounded;
use gpui::TestAppContext;
use serde_json::{Value, json};

use super::*;
use crate::words::Lang;

const DEFAULT: bool = cfg!(not(target_os = "macos"));

fn setup() -> (tempfile::TempDir, Preferences, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    (home, kept, desk)
}

fn stored(kept: &Preferences) -> Option<Value> {
    kept.get(ISLAND).unwrap()
}

fn refresh(tray: &Quiet, kept: &Preferences, desk: &Desk) -> IslandRead {
    let ticket = tray.0.borrow_mut().request(false).unwrap();
    IslandRead::new(ticket, kept, desk)
}

#[test]
fn missing_values_follow_the_platform_and_do_not_create_an_unchanged_setting() {
    let (home, kept, desk) = setup();
    let original = desk.read_behavior();
    assert_eq!(value(&original), Ok(DEFAULT));
    let unchanged = save(&desk, original, DEFAULT);
    assert_eq!(unchanged.result, Ok(DEFAULT));
    assert!(!home.path().join("settings.json").exists());
    let changed = save(&desk, unchanged.latest, !DEFAULT);
    assert_eq!(changed.result, Ok(!DEFAULT));
    assert_eq!(stored(&kept), Some(json!({"scenes":{"quiet_in_fullscreen":!DEFAULT}})));
    let reset = save(&desk, changed.latest, DEFAULT);
    assert_eq!(value(&reset.latest), Ok(DEFAULT));
    assert_eq!(stored(&kept), Some(json!({"scenes":{}})));
}

#[test]
fn a_display_fallback_never_repairs_an_invalid_switch_or_parent() {
    let (_home, kept, desk) = setup();
    for raw in [
        Value::Null, json!([]), json!({"scenes":false}), json!({"scenes":null}),
        json!({"scenes":{"quiet_in_fullscreen":null}}),
        json!({"scenes":{"quiet_in_fullscreen":0}}),
        json!({"scenes":{"quiet_in_fullscreen":"false","apps":[1]}}),
    ] {
        kept.set(ISLAND, &raw).unwrap();
        let original = desk.read_behavior();
        assert_eq!(value(&original), Err(InvalidData));
        let report = save(&desk, original, !DEFAULT);
        assert_eq!(report.result, Err(InvalidData));
        assert_eq!(value(&report.latest), Err(InvalidData));
        assert_eq!(desk.island().0.scenes.quiet_in_fullscreen, DEFAULT);
        assert_eq!(stored(&kept), Some(raw));
    }
}

#[test]
fn a_switch_damaged_after_display_is_left_alone_and_reported_with_the_active_default() {
    let (_home, kept, desk) = setup();
    let tray = Quiet::default();
    let shown = refresh(&tray, &kept, &desk);
    assert_eq!(tray.accept(shown).unwrap().1, DEFAULT);
    let raw = json!({"scenes":{"quiet_in_fullscreen":"wrong","apps":[]}});
    kept.set(ISLAND, &raw).unwrap();
    let mut queue = tray.0.borrow_mut();
    assert!(queue.start(!DEFAULT));
    let report = save(&desk, queue.original.take().unwrap(), !DEFAULT);
    assert_eq!(queue.next(report), None);
    drop(queue);
    let latest = refresh(&tray, &kept, &desk);
    let (_, on, _, _) = tray.accept(latest).unwrap();
    assert_eq!(on, DEFAULT);
    assert_eq!(tray.0.borrow_mut().take_result(on), Some(Err(InvalidData)));
    assert_eq!(stored(&kept), Some(raw));
}

#[test]
fn page_resizing_and_rule_edits_survive_a_click_from_an_older_tray() {
    let (home, kept, desk) = setup();
    let original = desk.read_behavior();
    let island = json!({
        "scenes":{"apps":[{"process":"editor","action":"quiet","future":true}],
                  "never_fullscreen":[{"process":"player"}],"extra":[3,4]},
        "bar_items":[{"id":"node#clock","zone":"right","future":2}],
        "page_sizes":{"rust/main":{"width":640,"height":440},"other":"unknown"},
        "layout":{"order":["node/main","rust/main"]},"wishes":{"order":["node"]},
        "open_delay_ms":215,"bar_fixed_width":530,"extra":{"later":1}
    });
    kept.set(ISLAND, &island).unwrap();
    kept.set("notices", &json!({"paused":true,"extra":2})).unwrap();
    kept.set("wings", &json!({"left":{"width":90}})).unwrap();
    let start = Barrier::new(2);
    let report = std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            start.wait();
            save(&desk, original, !DEFAULT)
        });
        start.wait();
        kept.edit(|parts| {
            let island = parts.get_mut(ISLAND).unwrap();
            island["page_sizes"]["rust/main"]["width"] = json!(720);
            island["scenes"]["apps"][0]["process"] = json!("game");
            island["trigger"] = json!("click");
            Ok(())
        }).unwrap();
        writer.join().unwrap()
    });
    assert_eq!(report.result, Ok(!DEFAULT));
    let mut expected = island;
    expected["page_sizes"]["rust/main"]["width"] = json!(720);
    expected["scenes"]["apps"][0]["process"] = json!("game");
    expected["trigger"] = json!("click");
    expected["scenes"]["quiet_in_fullscreen"] = json!(!DEFAULT);
    let disk = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(stored(&disk), Some(expected));
    assert_eq!(disk.get::<Value>("notices").unwrap(), Some(json!({"paused":true,"extra":2})));
    assert_eq!(disk.get::<Value>("wings").unwrap(), Some(json!({"left":{"width":90}})));
}

#[test]
fn a_matching_external_edit_is_not_inverted_or_rewritten_but_a_changed_default_conflicts() {
    let (_home, kept, desk) = setup();
    let before = desk.read_behavior();
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| send.send(part.to_owned()).unwrap());
    let explicit = json!({"scenes":{"quiet_in_fullscreen":DEFAULT}});
    kept.set(ISLAND, &explicit).unwrap();
    let conflict = save(&desk, before.clone(), !DEFAULT);
    assert_eq!(conflict.result, Err(Conflict));
    assert_eq!(value(&conflict.latest), Ok(DEFAULT));
    assert_eq!(stored(&kept), Some(explicit));
    let target = json!({"scenes":{"quiet_in_fullscreen":!DEFAULT}});
    kept.set(ISLAND, &target).unwrap();
    assert_eq!(save(&desk, before, !DEFAULT).result, Ok(!DEFAULT));
    assert_eq!(stored(&kept), Some(target));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [ISLAND, ISLAND]);
}

#[test]
fn another_window_can_reverse_the_write_before_the_receipt() {
    let (_home, kept, desk) = setup();
    let once = Mutex::new(Some(kept.clone()));
    kept.on_change(move |part| {
        let other = once.lock().unwrap().take();
        if let Some(other) = other {
            other.set(part, &json!({"scenes":{"apps":[]}})).unwrap();
        }
    });
    let report = save(&desk, desk.read_behavior(), !DEFAULT);
    assert_eq!(report.result, Err(Conflict));
    assert_eq!(value(&report.latest), Ok(DEFAULT));
    assert_eq!(stored(&kept), Some(json!({"scenes":{"apps":[]}})));
}

#[test]
fn late_reads_cannot_replace_a_newer_choice_or_a_new_pause() {
    let (_home, kept, desk) = setup();
    let tray = Quiet::default();
    let old = refresh(&tray, &kept, &desk);
    kept.set(ISLAND, &json!({"scenes":{"quiet_in_fullscreen":!DEFAULT}})).unwrap();
    let earlier = refresh(&tray, &kept, &desk);
    kept.set("notices", &json!({"paused":true})).unwrap();
    let ticket = tray.0.borrow_mut().request(true).unwrap();
    let latest = IslandRead::new(ticket, &kept, &desk);
    assert!(tray.accept(earlier).is_none());
    let (island, on, notices, _) = tray.accept(latest).unwrap();
    assert_eq!(island.scenes.quiet_in_fullscreen, !DEFAULT);
    assert_eq!(on, !DEFAULT);
    assert!(notices.paused);
    assert_eq!(tray.0.borrow_mut().take_result(on), Some(Ok(())));
    assert!(tray.accept(old).is_none());
    let previous = refresh(&tray, &kept, &desk);
    assert!(tray.0.borrow_mut().start(DEFAULT));
    assert!(tray.accept(previous).is_none());
    assert!(tray.0.borrow_mut().request(false).is_none());
}

#[test]
fn a_reversal_after_the_last_write_but_before_refresh_is_reported_once() {
    let (_home, kept, desk) = setup();
    let tray = Quiet::default();
    let before = refresh(&tray, &kept, &desk);
    assert_eq!(tray.accept(before).unwrap().1, DEFAULT);
    let mut queue = tray.0.borrow_mut();
    assert!(queue.start(!DEFAULT));
    let report = save(&desk, queue.original.take().unwrap(), !DEFAULT);
    assert_eq!(report.result, Ok(!DEFAULT));
    assert_eq!(queue.next(report), None);
    drop(queue);
    let late = refresh(&tray, &kept, &desk);
    kept.set(ISLAND, &json!({"scenes":{"quiet_in_fullscreen":DEFAULT}})).unwrap();
    let latest = refresh(&tray, &kept, &desk);
    let (_, on, _, _) = tray.accept(latest).unwrap();
    assert_eq!(on, DEFAULT);
    assert_eq!(tray.0.borrow_mut().take_result(on), Some(Err(Conflict)));
    assert!(tray.accept(late).is_none());
    assert_eq!(tray.0.borrow_mut().take_result(on), None);
}

fn three_clicks(cx: &mut TestAppContext, fail_last: bool) {
    let (home, kept, desk) = setup();
    let desk = Arc::new(desk);
    let (events, mut inbox) = unbounded();
    let (bridge, _teller) = Bridge::new(true);
    let tray = Quiet::listen(&bridge, events.clone());
    let initial = json!({"scenes":{"quiet_in_fullscreen":false,"apps":[]}});
    kept.set(ISLAND, &initial).unwrap();
    let before = refresh(&tray, &kept, &desk);
    assert!(!tray.accept(before).unwrap().1);
    let path = home.path().join("settings.json");
    let (send, writes) = mpsc::channel();
    kept.on_change(move |part| {
        let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let on = saved[part]["scenes"]["quiet_in_fullscreen"].as_bool().unwrap_or(DEFAULT);
        send.send(on).unwrap();
        if fail_last && !on {
            fs::rename(&path, path.with_extension("saved")).unwrap();
            fs::create_dir(&path).unwrap();
        }
    });
    cx.update(|cx| {
        for on in [true, false, true] {
            bridge.deed(Deed::Quiet(on), cx);
        }
        bridge.deed(Deed::Settings, cx);
    });
    assert!(tray.pending());
    let Event::TrayDeed(Deed::Quiet(first)) = inbox.try_recv().unwrap() else { panic!("missing save") };
    assert!(matches!(inbox.try_recv(), Ok(Event::TrayDeed(Deed::Settings))));
    tray.save(first, desk.clone(), events, &mut cx.to_async());
    cx.run_until_parked();
    assert!(matches!(inbox.try_recv(), Ok(Event::Tastes)));
    assert!(inbox.try_recv().is_err());
    let latest = refresh(&tray, &kept, &desk);
    let (island, on, _, _) = tray.accept(latest).unwrap();
    let result = tray.0.borrow_mut().take_result(on);
    assert_eq!(tray.0.borrow_mut().take_result(on), None);
    assert!(!tray.pending());
    assert_eq!(island.scenes.quiet_in_fullscreen, on);
    assert_eq!(desk.island().0.scenes.quiet_in_fullscreen, on);
    if fail_last {
        assert_eq!(writes.try_iter().collect::<Vec<_>>(), [true, false]);
        assert!(!on);
        assert_eq!(result, Some(Err(WriteFailed)));
    } else {
        assert_eq!(writes.try_iter().collect::<Vec<_>>(), [true, false, true]);
        assert!(on);
        assert_eq!(result, Some(Ok(())));
    }
}

#[gpui::test]
fn three_clicks_before_the_first_write_finish_in_click_order(cx: &mut TestAppContext) {
    three_clicks(cx, false);
}

#[gpui::test]
fn a_failed_third_click_restores_the_second_and_reports_once(cx: &mut TestAppContext) {
    three_clicks(cx, true);
}

#[test]
fn warnings_include_the_effective_switch_in_both_languages() {
    for error in [Conflict, WriteFailed, InvalidData] {
        for (on, zh, en) in [(true, "开启", "on."), (false, "关闭", "off.")] {
            let chinese = feedback::message(Lang::Zh, on, error);
            let english = feedback::message(Lang::En, on, error);
            assert!(chinese.contains("未保存") && chinese.ends_with(zh));
            assert!(english.to_lowercase().contains("not saved") && english.ends_with(en));
        }
    }
}

#[test]
fn a_new_click_or_a_changed_value_retires_the_previous_warning() {
    let (_home, kept, desk) = setup();
    let tray = Quiet::default();
    let (cancel, mut stop) = oneshot::channel();
    tray.0.borrow_mut().warning = Some((DEFAULT, cancel));
    let unchanged = refresh(&tray, &kept, &desk);
    assert!(tray.accept(unchanged).is_some());
    assert!(matches!(stop.try_recv(), Ok(None)));
    kept.set(ISLAND, &json!({"scenes":{"quiet_in_fullscreen":!DEFAULT}})).unwrap();
    let changed = refresh(&tray, &kept, &desk);
    assert!(tray.accept(changed).is_some());
    assert!(stop.try_recv().is_err());
    let (cancel, mut stop) = oneshot::channel();
    tray.0.borrow_mut().warning = Some((!DEFAULT, cancel));
    assert!(tray.0.borrow_mut().start(DEFAULT));
    assert!(stop.try_recv().is_err());
}
