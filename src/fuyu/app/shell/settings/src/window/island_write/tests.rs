use std::{fs, sync::Arc};

use app_kernel::Preferences;
use app_kit::{Spec, Theme, form::Value::{Flag, Number, Text}, install};
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::*;
use crate::{Desk, Source, Target, tests::{source::{Told, facts, offer}, words}};

const DELAY: &str = "island/open_delay_ms";

fn setup() -> (tempfile::TempDir, Preferences, Arc<Desk>) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    (home, kept, desk)
}

fn open(
    cx: &mut TestAppContext,
    source: Arc<dyn Source>,
    lang: Lang,
) -> (Entity<SettingsWindow>, &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec { lang, ..Spec::default() }), cx));
    let (shown, cx) = cx.add_window_view(|window, cx| {
        SettingsWindow::new(source, Target::Page("opening"), window, cx)
    });
    cx.run_until_parked();
    (shown, cx)
}

#[gpui::test]
fn rapid_edits_keep_their_order_and_read_back_external_fields(cx: &mut TestAppContext) {
    let (_home, kept, desk) = setup();
    let (shown, cx) = open(cx, desk, Lang::En);
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| {
            view.change(DELAY, &Number(150.0), window, cx);
            view.change(DELAY, &Number(450.0), window, cx);
            view.change("island/shows_name", &Flag(true), window, cx);
            assert_eq!(view.island.open_delay_ms, 450.0);
        });
        kept.set("island", &json!({
            "bar_items":[{"id":"node/thing#bar","zone":"left","custom":1}],
            "scenes":{"quiet_in_fullscreen":false},"extra":42,
        })).unwrap();
    });
    cx.run_until_parked();
    let saved = kept.get::<Json>("island").unwrap().unwrap();
    assert_eq!(saved, json!({
        "bar_items":[{"id":"node/thing#bar","zone":"left","custom":1}],
        "scenes":{"quiet_in_fullscreen":false},"extra":42,
        "open_delay_ms":450.0,"shows_name":true
    }));
    shown.read_with(cx, |view, _| {
        assert_eq!(view.island.open_delay_ms, 450.0);
        assert_eq!(view.island.bar_items[0].id, "node/thing#bar");
        assert!(view.problem.is_none());
    });
}

#[gpui::test]
fn a_conflict_does_not_authorize_the_next_queued_value_or_cancel_unrelated_edits(cx: &mut TestAppContext) {
    let (_home, kept, desk) = setup();
    let (shown, cx) = open(cx, desk, Lang::En);
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| {
            view.change(DELAY, &Number(200.0), window, cx);
            view.change(DELAY, &Number(50.0), window, cx);
            view.change("island/arrows", &Flag(false), window, cx);
        });
        kept.set("island", &json!({"open_delay_ms":350})).unwrap();
    });
    cx.run_until_parked();
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"open_delay_ms":350,"arrows":false})));
    shown.read_with(cx, |view, _| {
        assert_eq!(view.island.open_delay_ms, 350.0);
        let warning = view.problem.as_ref().unwrap();
        assert_eq!(warning.matches("Hover time").count(), 1);
        assert!(warning.contains("Conflicting") && warning.contains("not submitted"));
        assert!(!warning.contains("Write failed"));
    });
}

#[gpui::test]
fn a_changed_parent_stops_a_preview_edit_and_refreshes_the_form(cx: &mut TestAppContext) {
    let (_home, kept, desk) = setup();
    kept.set("island", &json!({"trigger":"preview"})).unwrap();
    let (shown, cx) = open(cx, desk, Lang::Zh);
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| {
            view.change("island/peek_auto_expand_ms", &Text("1500".into()), window, cx);
        });
        kept.set("island", &json!({"trigger":"click"})).unwrap();
    });
    cx.run_until_parked();
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"trigger":"click"})));
    shown.read_with(cx, |view, cx| {
        assert!(view.problem.as_ref().unwrap().contains("冲突"));
        assert!(view.form.read(cx).value("island/peek_auto_expand_ms").is_none());
    });
}

#[gpui::test]
fn closing_does_not_retry_a_failed_write_and_reopening_reports_it_once(cx: &mut TestAppContext) {
    let (home, kept, desk) = setup();
    let path = home.path().join("settings.json");
    let (shown, first) = open(cx, desk.clone(), Lang::Zh);
    fs::create_dir(&path).unwrap();
    first.update(move |window, cx| {
        shown.update(cx, |view, cx| {
            view.change(DELAY, &Number(200.0), window, cx);
            view.change(DELAY, &Number(450.0), window, cx);
        });
        window.remove_window();
    });
    first.run_until_parked();
    fs::remove_dir(path).unwrap();
    let (shown, next) = open(cx, desk.clone(), Lang::En);
    shown.read_with(next, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert_eq!(message.matches("Hover time").count(), 1);
        assert_eq!(message.matches("Write failed").count(), 1);
        assert!(message.contains("not submitted") && !message.contains("Conflict"));
        assert!(!message.contains("200") && !message.contains("450"));
        assert_eq!(view.island.open_delay_ms, 0.0);
    });
    next.update(move |window, _| {
        drop(shown);
        window.remove_window();
    });
    next.run_until_parked();
    let (shown, last) = open(cx, desk, Lang::Zh);
    shown.read_with(last, |view, _| assert!(view.problem.is_none()));
    assert_eq!(kept.get::<Json>("island").unwrap(), None);
}

#[gpui::test]
fn an_undelivered_receipt_reaches_an_already_reopened_window(cx: &mut TestAppContext) {
    let (home, kept, desk) = setup();
    let mut edits = Edits { mailbox: desk.island_failures().unwrap(), ..Edits::default() };
    let (mut island, _) = edits.loaded(desk.island_snapshot());
    let work = edits.plan(&mut island, &Facts::default(), DELAY, &Number(500.0), [false; 2]);
    fs::create_dir(home.path().join("settings.json")).unwrap();
    let receipt = work.save(|edit| desk.edit_island(edit));
    let (shown, cx) = open(cx, desk, Lang::Zh);
    drop(receipt);
    cx.run_until_parked();
    shown.read_with(cx, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert!(message.contains("悬停") && message.contains("写入失败"));
    });
    assert_eq!(kept.get::<Json>("island").unwrap(), None);
}

#[gpui::test]
fn closing_right_after_receiving_an_error_keeps_the_failure_but_not_the_request(cx: &mut TestAppContext) {
    let (home, kept, desk) = setup();
    let path = home.path().join("settings.json");
    let (shown, first) = open(cx, desk.clone(), Lang::En);
    fs::create_dir(&path).unwrap();
    first.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(DELAY, &Number(200.0), window, cx));
    });
    first.run_until_parked();
    shown.read_with(first, |view, _| {
        assert!(view.problem.as_ref().unwrap().contains("Write failed"));
        assert_eq!(view.island.open_delay_ms, 0.0);
    });
    fs::remove_dir(path).unwrap();
    first.update(move |window, _| {
        drop(shown);
        window.remove_window();
    });
    first.run_until_parked();
    let (shown, next) = open(cx, desk, Lang::Zh);
    shown.read_with(next, |view, _| {
        assert!(view.problem.as_ref().unwrap().contains("写入失败"));
        assert_eq!(view.island.open_delay_ms, 0.0);
    });
    assert_eq!(kept.get::<Json>("island").unwrap(), None);
}

#[gpui::test]
fn the_second_receipt_updates_the_reopened_warning_without_delivering_it_twice(cx: &mut TestAppContext) {
    let (home, kept, desk) = setup();
    let path = home.path().join("settings.json");
    let (shown, first) = open(cx, desk.clone(), Lang::Zh);
    let [parent, child] = first.update(|_, cx| {
        shown.update(cx, |view, _| {
            [200.0, 450.0].map(|ms| {
                view.plugin_views.options.writing();
                let Work::Island(work) = view.island_work(DELAY, &Number(ms)) else { panic!() };
                work
            })
        })
    });
    fs::create_dir(&path).unwrap();
    let mut writes = 0;
    let reply = parent.save(|edit| {
        writes += 1;
        desk.edit_island(edit)
    });
    first.update(move |window, cx| {
        shown.update(cx, |view, cx| view.receive_island(reply, window, cx));
        drop(shown);
        window.remove_window();
    });
    first.run_until_parked();
    fs::remove_dir(path).unwrap();
    let (shown, next) = open(cx, desk.clone(), Lang::Zh);
    shown.read_with(next, |view, _| assert!(view.problem.as_ref().unwrap().contains("写入失败")));
    kept.set("island", &json!({"open_delay_ms":200.0})).unwrap();
    drop(child.save(|edit| {
        writes += 1;
        desk.edit_island(edit)
    }));
    assert_eq!(writes, 1);
    next.run_until_parked();
    shown.read_with(next, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert_eq!(message.matches("写入失败").count(), 1);
        assert!(message.contains("未提交") && !message.contains("冲突"));
        assert_eq!(view.island.open_delay_ms, 200.0);
    });
    next.update(|window, cx| {
        install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx);
        window.refresh();
    });
    next.run_until_parked();
    shown.read_with(next, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert_eq!(message.matches("Hover time").count(), 1);
        assert!(message.contains("Write failed") && message.contains("not submitted"));
        assert!(!message.contains("悬停"));
    });
    next.update(move |window, _| {
        drop(shown);
        window.remove_window();
    });
    next.run_until_parked();
    let (shown, last) = open(cx, desk, Lang::Zh);
    shown.read_with(last, |view, _| assert!(view.problem.is_none()));
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"open_delay_ms":200.0})));
}

#[gpui::test]
fn newer_independent_results_win_even_when_the_old_receipt_arrives_last(cx: &mut TestAppContext) {
    let (home, kept, desk) = setup();
    let path = home.path().join("settings.json");
    let mut edits = Edits { mailbox: desk.island_failures().unwrap(), ..Edits::default() };
    let (mut island, _) = edits.loaded(desk.island_snapshot());
    let old = edits.plan(&mut island, &Facts::default(), DELAY, &Number(150.0), [false; 2]);
    fs::create_dir(&path).unwrap();
    let late = old.save(|edit| desk.edit_island(edit));
    fs::remove_dir(path).unwrap();
    let (shown, cx) = open(cx, desk, Lang::En);
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(DELAY, &Number(200.0), window, cx));
        kept.set("island", &json!({"open_delay_ms":350})).unwrap();
    });
    cx.run_until_parked();
    drop(late);
    cx.run_until_parked();
    shown.read_with(cx, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert_eq!(message.matches("Hover time").count(), 1);
        assert!(message.contains("Conflicting") && !message.contains("Write failed"));
    });
    cx.update(|window, cx| {
        shown.update(cx, |view, cx| view.change(DELAY, &Number(450.0), window, cx));
    });
    cx.run_until_parked();
    shown.read_with(cx, |view, _| assert!(view.problem.is_none()));
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"open_delay_ms":450.0})));
}

#[test]
fn a_newer_success_clears_only_its_own_chain_even_if_it_finishes_first() {
    let source = Told::default();
    let data = Facts::default();
    let mut old = Edits { mailbox: source.island_failures.clone(), ..Edits::default() };
    let (mut shown, _) = old.loaded(source.island_snapshot());
    let [first, second] = [100.0, 150.0].map(|ms| {
        old.plan(&mut shown, &data, DELAY, &Number(ms), [false; 2])
    });
    let other = old.plan(&mut shown, &data, "island/arrows", &Flag(false), [false; 2]);
    let mut next = Edits { mailbox: source.island_failures.clone(), ..Edits::default() };
    let (mut shown, _) = next.loaded(source.island_snapshot());
    let fresh = next.plan(&mut shown, &data, DELAY, &Number(300.0), [false; 2]);
    assert!(fresh.save(|edit| source.edit_island(edit)).result.is_ok());
    drop(first.save(|_| Err(IslandError::WriteFailed)));
    drop(second.save(|_| panic!("a dependent change reached the writer")));
    drop(other.save(|_| Err(IslandError::Other("draft /private/settings.json".into()))));
    let failures = source.island_failures.take();
    assert_eq!(failures.len(), 1);
    let message = failures.values().next().unwrap().message(Lang::En, true);
    assert!(message.contains("Page arrows") && !message.contains("Hover time"));
    assert!(!message.contains("draft") && !message.contains("settings.json"));
    assert_eq!(source.island().0.open_delay_ms, 300.0);
}

#[test]
fn matching_page_titles_keep_their_own_results_and_do_not_cross_desks() {
    let (home, _, desk) = setup();
    let (_, _, other) = setup();
    let mut data = Facts::default();
    for (key, name) in [("rust#page", "North"), ("node/more#page.1/a", "South")] {
        let mut page = offer(key);
        page.from = words(name, name);
        page.title = words("主页", "Main");
        data.pages.push(page);
    }
    let mut edits = Edits { mailbox: desk.island_failures().unwrap(), ..Edits::default() };
    let (mut shown, _) = edits.loaded(desk.island_snapshot());
    let [first, second] = ["island/wing_page/rust#page", "island/wing_page/node/more#page.1/a"]
        .map(|key| edits.plan(&mut shown, &data, key, &Text("right".into()), [false; 2]));
    fs::create_dir(home.path().join("settings.json")).unwrap();
    let first = first.save(|edit| desk.edit_island(edit));
    drop(second.save(|edit| desk.edit_island(edit)));
    drop(first);
    assert!(other.island_failures().unwrap().take().is_empty());
    let failures = desk.island_failures().unwrap().take();
    let messages: Vec<_> = failures.values().map(|f| f.message(Lang::En, false)).collect();
    assert_eq!(messages.len(), 2);
    assert!(messages[0].contains("North") && messages[1].contains("South"));
    assert!(messages.iter().all(|m| m.contains("Write failed") && !m.contains('#')));
}

#[test]
fn reordering_and_hiding_pages_share_one_cause_across_both_slots() {
    let data = facts();
    let mut edits = Edits::default();
    let (mut shown, _) = edits.loaded(Told::default().island_snapshot());
    let pending = [
        vec!["second#c", "first#a"],
        vec!["first#a", "first#b", "second#c"],
        vec!["first#b", "first#a"],
    ].map(|pages| {
        let value = Value::Many(pages.into_iter().map(Into::into).collect());
        edits.plan(&mut shown, &data, "island/layout.pages", &value, [false; 2])
    });
    let mut writes = 0;
    let [first, second, third] = pending.map(|work| work.save(|_| {
        writes += 1;
        Err(IslandError::WriteFailed)
    }));
    assert_eq!(writes, 1);
    drop(third);
    let failures = edits.mailbox.take();
    assert_eq!(failures.len(), 1);
    let text = failures.values().next().unwrap().message(Lang::Zh, true);
    assert_eq!(text.matches("写入失败").count(), 1);
    assert_eq!(text.matches("未提交").count(), 1);
    assert!(!text.contains('#') && !text.contains("冲突"));
    drop(second);
    drop(first);
    assert!(edits.mailbox.take().is_empty());
}

#[test]
fn two_rules_and_a_page_with_a_slash_are_distinct_operations() {
    let source = Told::default();
    let mut facts = facts();
    facts.pages.push(offer("node/a#more.1/b"));
    let mut edits = Edits::default();
    let (mut shown, _) = edits.loaded(source.island_snapshot());
    let operations = [
        ("island/scenes.apps", Value::Many(vec!["foo.exe".into(), "FOO".into(), "bar.exe".into()])),
        ("island/scenes.apps.action.foo.exe", Text("tuck".into())),
        ("island/scenes.apps.filled.foo.exe", Flag(true)),
        ("island/collapse_by_page.node/a#more.1/b", Text("outside".into())),
    ];
    let pending = operations.map(|(key, input)| edits.plan(&mut shown, &facts, key, &input, [false; 2]));
    for write in pending {
        assert!(write.save(|edit| source.edit_island(edit)).result.is_ok());
    }
    let saved = source.island().0;
    assert_eq!(saved, shown);
    assert_eq!(saved.scenes.apps.len(), 2);
    assert!(saved.scenes.apps[0].only_when_filled);
    assert!(!saved.scenes.apps[1].only_when_filled);
    assert!(saved.collapse_by_page.contains_key("node/a#more.1/b"));
}

#[test]
fn a_reset_then_another_edit_uses_absence_and_a_later_external_value_is_not_adopted() {
    let (_home, kept, desk) = setup();
    kept.set("island", &json!({"open_delay_ms":150})).unwrap();
    let mut edits = Edits::default();
    let (mut shown, _) = edits.loaded(desk.island_snapshot());
    let [clear, first, second] = [0.0, 500.0, 200.0].map(|ms| {
        edits.plan(&mut shown, &Facts::default(), DELAY, &Number(ms), [false; 2])
    });
    assert!(clear.save(|edit| desk.edit_island(edit)).result.is_ok());
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({})));
    assert!(first.save(|edit| desk.edit_island(edit)).result.is_ok());
    kept.set("island", &json!({"open_delay_ms":300})).unwrap();
    let reply = second.save(|edit| desk.edit_island(edit));
    let message = reply.result.as_ref().unwrap_err().message(Lang::En, true);
    assert!(message.contains("Conflicting") && !message.contains("not submitted"));
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"open_delay_ms":300})));
}

#[test]
fn a_failed_parent_cannot_be_replayed_by_a_child_even_if_the_external_choice_matches() {
    let (home, kept, desk) = setup();
    let mut edits = Edits::default();
    let (mut shown, _) = edits.loaded(desk.island_snapshot());
    let data = Facts::default();
    let parent = edits.plan(&mut shown, &data, "island/trigger", &Text("preview".into()), [false; 2]);
    let child = edits.plan(&mut shown, &data, "island/peek.layout", &Text("dual".into()), [false; 2]);
    let path = home.path().join("settings.json");
    fs::create_dir(&path).unwrap();
    let first = parent.save(|edit| desk.edit_island(edit));
    assert!(first.result.as_ref().unwrap_err().message(Lang::Zh, true).contains("写入失败"));
    fs::remove_dir(path).unwrap();
    kept.set("island", &json!({"trigger":"preview"})).unwrap();
    drop(child.save(|edit| desk.edit_island(edit)));
    drop(first);
    let failures = edits.mailbox.take();
    assert_eq!(failures.len(), 1);
    let message = failures.values().next().unwrap().message(Lang::Zh, true);
    assert!(message.contains("展开方式") && message.contains("预览布局"));
    assert_eq!(message.matches("写入失败").count(), 1);
    assert!(message.contains("未提交") && !message.contains("冲突"));
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"trigger":"preview"})));
}

#[gpui::test]
fn a_write_after_the_save_before_delivery_is_read_back_instead_of_the_stale_reply(cx: &mut TestAppContext) {
    let (_home, kept, desk) = setup();
    let (shown, cx) = open(cx, desk.clone(), Lang::En);
    let work = cx.update(|_, cx| {
        shown.update(cx, |view, _| {
            view.plugin_views.options.writing();
            view.island_work(DELAY, &Number(150.0))
        })
    });
    let Work::Island(work) = work else { panic!() };
    let reply = work.save(|edit| desk.edit_island(edit));
    assert!(reply.result.is_ok());
    kept.set("island", &json!({"open_delay_ms":400})).unwrap();
    cx.update(move |window, cx| {
        shown.update(cx, |view, cx| {
            view.receive_island(reply, window, cx);
            assert_eq!(view.island.open_delay_ms, 400.0);
            assert!(view.problem.as_ref().unwrap().contains("Conflicting"));
        });
    });
}

const PRESET: &str = "island/motion.preset";
const SPEED: &str = "island/motion.speed";

fn motion(view: &mut SettingsWindow, preset: &'static str, speed: f64) -> [Box<Pending>; 2] {
    [(PRESET, Text(preset.into())), (SPEED, Number(speed))].map(|(key, value)| {
        view.plugin_views.options.writing();
        let Work::Island(work) = view.island_work(key, &value) else { panic!() };
        work
    })
}

fn close(shown: Entity<SettingsWindow>, cx: &mut VisualTestContext) {
    cx.update(move |window, _| {
        drop(shown);
        window.remove_window();
    });
    cx.run_until_parked();
}

#[gpui::test]
fn two_failed_presets_list_speed_once_until_speed_is_saved(cx: &mut TestAppContext) {
    let (home, kept, desk) = setup();
    let path = home.path().join("settings.json");
    let (shown, first) = open(cx, desk.clone(), Lang::Zh);
    fs::create_dir(&path).unwrap();
    let mut writes = 0;
    for (preset, speed) in [("pop", 1.25), ("soft", 1.5)] {
        let pair = first.update(|_, cx| shown.update(cx, |view, _| motion(view, preset, speed)));
        for work in pair {
            let reply = work.save(|edit| {
                writes += 1;
                desk.edit_island(edit)
            });
            first.update(|window, cx| shown.update(cx, |view, cx| view.receive_island(reply, window, cx)));
        }
        first.run_until_parked();
        shown.read_with(first, |view, _| {
            let message = view.problem.as_ref().unwrap();
            assert_eq!(message.matches("开合动画 · 写入失败").count(), 1);
            assert_eq!(message.matches("动画速度").count(), 1);
            assert_eq!(message.matches("未提交").count(), 1);
            assert_eq!(view.island.motion, IslandSettings::default().motion);
        });
    }
    assert_eq!(writes, 2);
    assert_eq!(kept.get::<Json>("island").unwrap(), None);
    fs::remove_dir(path).unwrap();
    first.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(SPEED, &Number(1.75), window, cx);
    }));
    first.run_until_parked();
    shown.read_with(first, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert!(message.contains("开合动画 · 写入失败") && !message.contains("未提交"));
        assert_eq!(view.island.motion.speed, 1.75);
    });
    close(shown, first);
    let (shown, next) = open(cx, desk.clone(), Lang::En);
    shown.read_with(next, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert_eq!(message.matches("Animation · Write failed").count(), 1);
        assert!(!message.contains("Speed"));
    });
    close(shown, next);
    let (shown, last) = open(cx, desk, Lang::Zh);
    shown.read_with(last, |view, _| assert!(view.problem.is_none()));
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"motion":{"speed":1.75}})));
}

#[gpui::test]
fn a_late_speed_receipt_survives_closing_the_window_that_read_the_preset(cx: &mut TestAppContext) {
    let (home, kept, desk) = setup();
    let path = home.path().join("settings.json");
    let (shown, first) = open(cx, desk.clone(), Lang::Zh);
    let [parent, child] = first.update(|_, cx| shown.update(cx, |view, _| motion(view, "pop", 1.25)));
    close(shown, first);
    fs::create_dir(&path).unwrap();
    drop(parent.save(|edit| desk.edit_island(edit)));
    fs::remove_dir(path).unwrap();
    let (shown, next) = open(cx, desk.clone(), Lang::Zh);
    shown.read_with(next, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert_eq!(message.matches("开合动画 · 写入失败").count(), 1);
        assert!(!message.contains("动画速度"));
    });
    close(shown, next);
    let late = child.save(|_| panic!("speed was submitted"));
    let duplicate = late.result.as_ref().unwrap_err().clone();
    drop(late);
    let (shown, again) = open(cx, desk.clone(), Lang::En);
    shown.read_with(again, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert_eq!(message.matches("Speed · Not submitted").count(), 1);
        assert!(!message.contains("Animation") && !message.contains("Write failed"));
    });
    close(shown, again);
    desk.island_failures().unwrap().publish([duplicate]);
    let (shown, last) = open(cx, desk, Lang::Zh);
    shown.read_with(last, |view, _| assert!(view.problem.is_none()));
    assert_eq!(kept.get::<Json>("island").unwrap(), None);
}

#[gpui::test]
fn the_open_window_merges_late_speed_and_discards_receipts_older_than_a_save(cx: &mut TestAppContext) {
    let (home, kept, desk) = setup();
    let path = home.path().join("settings.json");
    let (shown, first) = open(cx, desk.clone(), Lang::Zh);
    let ([parent, child], later) = first.update(|_, cx| shown.update(cx, |view, _| {
        let pair = motion(view, "pop", 1.25);
        view.plugin_views.options.writing();
        let Work::Island(later) = view.island_work(SPEED, &Number(1.35)) else { panic!() };
        (pair, later)
    }));
    close(shown, first);
    fs::create_dir(&path).unwrap();
    drop(parent.save(|edit| desk.edit_island(edit)));
    fs::remove_dir(path).unwrap();
    let (shown, next) = open(cx, desk.clone(), Lang::En);
    shown.read_with(next, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert!(message.contains("Animation") && !message.contains("Speed"));
    });
    drop(child.save(|_| panic!("speed was submitted")));
    next.run_until_parked();
    shown.read_with(next, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert_eq!(message.matches("Animation · Write failed").count(), 1);
        assert_eq!(message.matches("Speed · Not submitted").count(), 1);
    });
    next.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(PRESET, &Text("soft".into()), window, cx);
    }));
    next.run_until_parked();
    shown.read_with(next, |view, _| {
        let message = view.problem.as_ref().unwrap();
        assert!(message.contains("Speed") && !message.contains("Animation"));
    });
    let stale = later.save(|_| panic!("the later speed was submitted"));
    next.update(|window, cx| shown.update(cx, |view, cx| {
        view.change(SPEED, &Number(1.75), window, cx);
    }));
    next.run_until_parked();
    drop(stale);
    next.run_until_parked();
    shown.read_with(next, |view, _| {
        assert!(view.problem.is_none());
        assert_eq!(view.island.motion.speed, 1.75);
    });
    close(shown, next);
    let (shown, last) = open(cx, desk, Lang::Zh);
    shown.read_with(last, |view, _| assert!(view.problem.is_none()));
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"motion":{"preset":"soft","speed":1.75}})));
}

#[test]
fn a_late_repeat_of_the_same_field_keeps_the_original_conflict_in_one_line() {
    let (_home, kept, desk) = setup();
    let mut edits = Edits { mailbox: desk.island_failures().unwrap(), ..Edits::default() };
    let (mut shown, _) = edits.loaded(desk.island_snapshot());
    let [first, second] = [200.0, 450.0].map(|ms| {
        edits.plan(&mut shown, &Facts::default(), DELAY, &Number(ms), [false; 2])
    });
    kept.set("island", &json!({"open_delay_ms":350})).unwrap();
    drop(first.save(|edit| desk.edit_island(edit)));
    let read = edits.mailbox.take();
    let message = read.values().next().unwrap().message(Lang::Zh, true);
    assert!(message.contains("冲突") && !message.contains("未提交"));
    drop(second.save(|_| panic!("the later value was submitted")));
    edits.mailbox.publish(read.into_values());
    let late = edits.mailbox.take();
    assert_eq!(late.len(), 1);
    let message = late.values().next().unwrap().message(Lang::En, true);
    assert_eq!(message.matches("Hover time").count(), 1);
    assert!(message.contains("Conflicting") && message.contains("not submitted"));
    edits.mailbox.publish(late.into_values());
    assert!(edits.mailbox.take().is_empty());
    assert_eq!(kept.get::<Json>("island").unwrap(), Some(json!({"open_delay_ms":350})));
}
