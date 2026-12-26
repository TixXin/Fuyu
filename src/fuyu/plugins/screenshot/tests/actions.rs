mod desk;

use desk::world::{Builder, OWNER, World};
use desk::{NOW, PICTURE, entry, page};
use fuyu_contracts_capture::actions::{
    Action, Actions, MAX_ACTIONS, MAX_MESSAGE, MAX_TEXT, MAX_TITLE, Place, RUN_MS, Ran, SERVICE,
};
use fuyu_contracts_plugins::commands::{CommandsV1, Plugin as Installed};
use fuyu_plugin::Failure;
use fuyu_plugin::api::{Closed, Point, Surface};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_capture::pick::{Chosen, MAX_BUTTONS, Then};
use fuyu_system_capture::screen::Point as ScreenPoint;
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::{Bounds, Window};
use fuyu_system_image::Error as ImageError;
use fuyu_system_image::ocr::Recognized;
use screenshot::Act;
use serde_json::json;

const PINS: &str = "@fuyu/pins";
const ASK: &str = "@fuyu/ask";
const SHELF: &str = "@fuyu/file-shelf";

fn action(id: &str, title: &str) -> Action {
    Action { id: id.to_owned(), title: title.to_owned(), icon: "pin".to_owned(), ..Action::default() }
}

fn toolbar_action(id: &str, title: &str, order: i32, key: &str) -> Action {
    Action {
        id: id.to_owned(),
        title: title.to_owned(),
        icon: "pin".to_owned(),
        order,
        places: vec![Place::Toolbar, Place::Card, Place::History],
        key: key.to_owned(),
        reads_text: false,
    }
}

fn window(name: &str, title: &str) -> Window {
    let app = App { name: name.to_owned(), file: format!("{name}.exe"), path: format!("C:/apps/{name}.exe"), own: false };
    Window { id: 1, title: title.to_owned(), app: Some(app), pid: 7, bounds: Bounds::default(), minimized: false, maximized: false }
}

fn set_plugins(world: &mut World, plugins: &[(&str, bool)]) {
    let list = plugins
        .iter()
        .map(|(id, on)| Installed { id: (*id).to_owned(), title: (*id).to_owned(), on: *on })
        .collect();
    world.desk.commands.set_plugins(list);
    world.emit(CommandsV1::changed(), &());
}

#[test]
fn service_is_provided_and_rejects_bad_registrations_atomically() {
    let mut world = Builder::new().start();
    assert!(world.serves.iter().any(|name| name == SERVICE));

    let no_plugin = world.call_raw(Vec::new(), SERVICE, "set", &Actions { actions: vec![action("pin", "贴住")] });
    assert_eq!(no_plugin.unwrap_err().code, Failure::BAD_PARAMS);
    let no_plugin_ran = world.call_raw(Vec::new(), SERVICE, "ran", &Ran { run: 1, ..Ran::default() });
    assert_eq!(no_plugin_ran.unwrap_err().code, Failure::BAD_PARAMS);

    let long_title = "一".repeat(MAX_TITLE + 8);
    world
        .call::<()>(PINS, SERVICE, "set", &Actions { actions: vec![action("pin", &long_title)] })
        .expect("valid action");

    let too_many: Vec<Action> = (0..=MAX_ACTIONS).map(|n| action(&format!("a{n}"), "好")).collect();
    let bad_batches = [
        vec![action("", "空编号")],
        vec![action("1bad", "数字开头")],
        vec![action("-bad", "横线开头")],
        vec![action("Bad", "大写字母")],
        vec![action("a/b", "带斜杠")],
        vec![action(&"a".repeat(64), "超长编号")],
        vec![action("ok", "   ")],
        vec![action("ok", "好"), action("", "半份坏的")],
        vec![action("dup", "一"), action("dup", "二")],
        too_many,
    ];
    for batch in bad_batches {
        let err = world.call::<()>(PINS, SERVICE, "set", &Actions { actions: batch }).unwrap_err();
        assert_eq!(err.code, Failure::BAD_PARAMS);
    }

    let state = world.state.clone().expect("state");
    let kept = &state["actions"]["registered"][PINS];
    assert_eq!(kept.as_array().map(Vec::len), Some(1));
    assert_eq!(kept[0]["id"], "pin");
    assert_eq!(kept[0]["title"].as_str().map(|s| s.chars().count()), Some(MAX_TITLE));

    let restarted = Builder::new().state(state).start();
    assert_eq!(restarted.wanted_count(), 0);
}

#[test]
fn wanted_fires_when_empty_and_for_unseen_open_plugins_only() {
    let mut world = Builder::new().plugins(&[(OWNER, true), (PINS, true)]).start();
    assert_eq!(world.wanted_count(), 1);
    world.call::<()>(PINS, SERVICE, "set", &Actions { actions: vec![action("pin", "贴住")] }).unwrap();

    set_plugins(&mut world, &[(OWNER, true), (PINS, true), (ASK, false)]);
    assert_eq!(world.wanted_count(), 1, "disabled plugins are not woken");

    let saved = world.state.clone().expect("state");
    let mut again = Builder::new().state(saved).plugins(&[(OWNER, true), (PINS, true), (ASK, false)]).start();
    assert_eq!(again.wanted_count(), 0, "known open plugins do not trigger wanted on restart");

    set_plugins(&mut again, &[(OWNER, true), (PINS, true), (ASK, true)]);
    assert_eq!(again.wanted_count(), 1, "newly enabled plugin triggers wanted once");

    let saved = again.state.clone().expect("state");
    let third = Builder::new().state(saved).plugins(&[(OWNER, true), (PINS, true), (ASK, true)]).start();
    assert_eq!(third.wanted_count(), 0);
}

#[test]
fn disabled_plugins_hide_buttons_while_uninstalled_ones_are_dropped() {
    let mut world = Builder::new().plugins(&[(OWNER, true), (PINS, true), (ASK, true)]).start();
    world.call::<()>(PINS, SERVICE, "set", &Actions { actions: vec![toolbar_action("pin", "贴住", 10, "t")] }).unwrap();
    world.call::<()>(ASK, SERVICE, "set", &Actions { actions: vec![toolbar_action("ask", "问 AI", 20, "q")] }).unwrap();

    set_plugins(&mut world, &[(OWNER, true), (PINS, false), (ASK, true)]);
    world.command("region");
    let open = world.desk.pick.opens().pop().expect("open");
    let ids: Vec<_> = open.buttons.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["save", "text", "translate", "redact", "long", "@fuyu/ask/ask"]);
    assert!(world.state.as_ref().expect("state")["actions"]["registered"][PINS].is_array(), "disabled stays in state");

    set_plugins(&mut world, &[(OWNER, true), (PINS, true), (ASK, true)]);
    let session = world.desk.pick.opens().len() as u64;
    world.emit(
        fuyu_system_capture::pick::ScreenPickV1::picked(),
        &fuyu_system_capture::pick::Picked { session, what: fuyu_system_capture::pick::What::Cancelled },
    );
    world.command("region");
    let open = world.desk.pick.opens().pop().expect("open");
    let ids: Vec<_> = open.buttons.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["save", "text", "translate", "redact", "long", "@fuyu/pins/pin", "@fuyu/ask/ask"]);

    set_plugins(&mut world, &[(OWNER, true), (ASK, true)]);
    assert!(world.state.as_ref().expect("state")["actions"]["registered"].get(PINS).is_none(), "uninstalled removed");
}

#[test]
fn toolbar_sorts_caps_at_max_buttons_and_drops_clashing_keys() {
    let mut world = Builder::new().start();
    world
        .call::<()>(
            ASK,
            SERVICE,
            "set",
            &Actions {
                actions: vec![
                    toolbar_action("b", "乙", 5, "t"),
                    toolbar_action("a", "甲", 5, "ctrl-s"),
                    toolbar_action("c", "丙", 50, "r"),
                ],
            },
        )
        .unwrap();
    world
        .call::<()>(
            PINS,
            SERVICE,
            "set",
            &Actions {
                actions: vec![
                    toolbar_action("pin", "贴住", -10, "t"),
                    toolbar_action("two", "二", 10, "u"),
                    toolbar_action("three", "三", 60, "v"),
                ],
            },
        )
        .unwrap();

    world.command("region");
    let open = world.desk.pick.opens().pop().expect("open");
    assert!(open.buttons.len() <= MAX_BUTTONS);
    let got: Vec<(&str, Option<&str>)> = open.buttons.iter().map(|b| (b.id.as_str(), b.key.as_deref())).collect();
    assert_eq!(
        got,
        [
            ("save", Some("ctrl-s")),
            ("text", None),
            ("translate", None),
            ("redact", None),
            ("long", None),
            ("@fuyu/pins/pin", Some("t")),
            ("@fuyu/ask/a", None),
            ("@fuyu/ask/b", None),
            ("@fuyu/pins/two", Some("u")),
            ("@fuyu/ask/c", None),
            ("@fuyu/pins/three", Some("v")),
        ]
    );

    let mut quick = Builder::new().setting("afterSelect", "copy").start();
    quick.call::<()>(PINS, SERVICE, "set", &Actions { actions: vec![toolbar_action("pin", "贴住", 0, "t")] }).unwrap();
    quick.command("region");
    assert!(quick.desk.pick.opens().pop().expect("open").buttons.is_empty());
}

#[test]
fn toolbar_action_closes_cover_keeps_region_queries_window_and_cleans_tmp_when_history_is_off() {
    let mut world = Builder::new().data_dir(r"C:\Users\me\fuyu-data").setting("historyDays", 0).start();
    world.desk.windows.set_windows(vec![window("Code", "lib.rs")]);
    world.call::<()>(PINS, SERVICE, "set", &Actions { actions: vec![toolbar_action("pin", "贴住", 0, "t")] }).unwrap();

    world.command("region");
    world.desk.fs.put(&format!("data/{OWNER}/tmp/run-1.png"), PICTURE);
    world.press_toolbar("@fuyu/pins/pin");

    assert!(world.desk.pick.finishes().iter().any(|f| f.then == Then::Close));
    let runs = world.runs();
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert_eq!((run.plugin.as_str(), run.action.as_str(), run.place), (PINS, "pin", Place::Toolbar));
    assert_eq!(run.picture.path, "C:/Users/me/fuyu-data/tmp/run-1.png");
    assert_eq!(run.picture.at, Some(ScreenPoint { x: 100, y: 50 }));
    assert_eq!((run.picture.width, run.picture.height), (640, 480));
    assert_eq!((run.picture.app.as_str(), run.picture.title.as_str()), ("Code", "lib.rs"));
    assert_eq!(world.desk.timer.set_for(&format!("run-{}", run.run)), Some(u64::from(RUN_MS)));

    let wrong = world.call::<bool>(ASK, SERVICE, "ran", &Ran { run: run.run, message: "抢答".to_owned(), ..Ran::default() }).unwrap();
    assert!(!wrong, "only the owner plugin can report ran");
    assert!(world.desk.fs.file(&format!("data/{OWNER}/tmp/run-1.png")).is_some());

    let accepted = world.call::<bool>(PINS, SERVICE, "ran", &Ran { run: run.run, message: "已贴上".to_owned(), ..Ran::default() }).unwrap();
    assert!(accepted);
    assert!(world.desk.fs.file(&format!("data/{OWNER}/tmp/run-1.png")).is_none(), "tmp picture removed on ran");
    assert!(world.desk.timer.set_ids().is_empty());
    assert_eq!(world.banner("card").expect("card").title, "已贴上");

    let stale = world.call::<bool>(PINS, SERVICE, "ran", &Ran { run: run.run, ..Ran::default() }).unwrap();
    assert!(!stale);

    world.command("last");
    assert_eq!(world.desk.pick.opens().pop().expect("last").chosen, Some(Chosen::Area(desk::area())));
}

#[test]
fn timeout_and_startup_both_clean_tmp_files_and_report_failure_in_both_languages() {
    let mut world = Builder::new().locale("en").setting("historyDays", 0).start();
    world.call::<()>(PINS, SERVICE, "set", &Actions { actions: vec![toolbar_action("pin", "Pin", 0, "t")] }).unwrap();
    world.command("region");
    world.desk.fs.put(&format!("data/{OWNER}/tmp/run-1.png"), PICTURE);
    world.press_toolbar("@fuyu/pins/pin");
    let run_id = world.runs()[0].run;

    let due = Due { id: format!("run-{run_id}"), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    world.emit(TimerV1::due(), &due);
    assert!(world.desk.fs.file(&format!("data/{OWNER}/tmp/run-1.png")).is_none(), "tmp picture removed on timeout");
    assert_eq!(world.banner("card").expect("card").title, "Could not finish the action");
    assert!(!world.call::<bool>(PINS, SERVICE, "ran", &Ran { run: run_id, ..Ran::default() }).unwrap());

    let orphan_builder = Builder::new();
    orphan_builder.desk.fs.put(&format!("data/{OWNER}/tmp/orphan.png"), PICTURE);
    let cleaned = orphan_builder.start();
    assert!(cleaned.desk.fs.file(&format!("data/{OWNER}/tmp/orphan.png")).is_none(), "startup cleans orphan tmp files");
}

#[test]
fn card_and_history_actions_deduplicate_handle_problems_and_plugin_shutdown() {
    let mut world = Builder::new().plugins(&[(OWNER, true), (ASK, true), (SHELF, true)]).start();
    world.desk.windows.set_windows(vec![window("Browser", "Docs")]);
    world.call::<()>(ASK, SERVICE, "set", &Actions { actions: vec![action("ask", "问 AI")] }).unwrap();
    world.call::<()>(SHELF, SERVICE, "set", &Actions { actions: vec![action("keep", "暂存")] }).unwrap();

    world.command("region");
    world.finish_shot();
    let card = world.banner("card").expect("card");
    let labels: Vec<_> = card.buttons.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels, ["问 AI", "暂存"]);

    let card_surface = Surface::new(Point::Banner, "card");
    world.act_on(card_surface.clone(), &Act::CardAction(ASK.to_owned(), "ask".to_owned()));
    world.act_on(card_surface.clone(), &Act::CardAction(ASK.to_owned(), "ask".to_owned()));
    assert_eq!(world.runs().len(), 1, "duplicate press while running is ignored");
    assert_eq!((world.runs()[0].picture.app.as_str(), world.runs()[0].picture.title.as_str()), ("Browser", "Docs"));
    assert_eq!(world.runs()[0].picture.at, None);

    world.close_banner("card", Closed::Acted);
    let long_problem = "错".repeat(MAX_MESSAGE + 20);
    world
        .call::<bool>(ASK, SERVICE, "ran", &Ran { run: world.runs()[0].run, problem: Some(long_problem), ..Ran::default() })
        .unwrap();
    let shown = world.banner("card").expect("card stays on problem");
    assert_eq!(shown.title.chars().count(), MAX_MESSAGE);
    assert_eq!(shown.buttons.len(), 2, "buttons remain so user can retry");

    world.act_on(card_surface.clone(), &Act::CardAction(ASK.to_owned(), "ask".to_owned()));
    assert_eq!(world.runs().len(), 2, "can retry after problem");
    set_plugins(&mut world, &[(OWNER, true), (ASK, false), (SHELF, true)]);
    let after_off = world.banner("card").expect("card after plugin turned off");
    assert_eq!(after_off.title, "操作没能完成");
    let left_buttons: Vec<_> = after_off.buttons.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(left_buttons, ["暂存"]);

    world.act_on(card_surface, &Act::CardAction(SHELF.to_owned(), "keep".to_owned()));
    let run_id = world.runs()[2].run;
    world.call::<bool>(SHELF, SERVICE, "ran", &Ran { run: run_id, message: String::new(), ..Ran::default() }).unwrap();
    assert!(world.banner("card").is_none(), "empty message dismisses the card");
}

#[test]
fn reads_text_uses_short_history_cache_rereads_truncated_and_tolerates_ocr_errors() {
    let short = entry("short.png", NOW - 2_000, Some("cached short"));
    let truncated = entry("long.png", NOW - 1_000, Some(&"字".repeat(1_000)));
    let mut world = Builder::new().state(json!({ "history": [short, truncated] })).start();
    let reader = Action { reads_text: true, ..action("read", "读字") };
    world.call::<()>(ASK, SERVICE, "set", &Actions { actions: vec![reader] }).unwrap();

    let rows = world.rows("history", 0, 10).rows;
    let button_names: Vec<_> = rows[0].buttons.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(button_names, ["复制", "读字", "删除"]);

    world.act_on(page(), &Act::HistoryAction("short.png".to_owned(), ASK.to_owned(), "read".to_owned()));
    assert_eq!(world.desk.ocr.asked().len(), 0, "short cached text is used without re-running OCR");
    assert_eq!(world.runs()[0].picture.text, "cached short");
    assert_eq!((world.runs()[0].picture.app.as_str(), world.runs()[0].picture.title.as_str()), ("", ""));

    let huge = "文".repeat(MAX_TEXT + 500);
    world.desk.ocr.set_text(Recognized { text: huge, ..Recognized::default() });
    world.act_on(page(), &Act::HistoryAction("long.png".to_owned(), ASK.to_owned(), "read".to_owned()));
    assert_eq!(world.desk.ocr.asked().len(), 1, "1000-char cached text is re-read for full text");
    assert_eq!(world.runs()[1].picture.text.chars().count(), MAX_TEXT);

    let uncached = entry("none.png", NOW, None);
    let mut broken = Builder::new().setting("historyText", false).state(json!({ "history": [uncached] })).start();
    broken.desk.ocr.set_failure(Some(ImageError::unsupported("no language")));
    broken
        .call::<()>(ASK, SERVICE, "set", &Actions { actions: vec![Action { reads_text: true, ..action("read", "读字") }] })
        .unwrap();
    broken.act_on(page(), &Act::HistoryAction("none.png".to_owned(), ASK.to_owned(), "read".to_owned()));
    assert_eq!(broken.runs().len(), 1, "OCR failure does not block Run");
    assert_eq!(broken.runs()[0].picture.text, "");
}
