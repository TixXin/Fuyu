mod world;

use std::collections::BTreeMap;

use agent_history::{Act, AgentHistory, LIST, SEARCH_INPUT};
use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_contracts_agents::jump::{Landed, Reach};
use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::api::{Frame, Inbound, UserAct};
use fuyu_plugin::fake::LOCALES;
use fuyu_plugin::view::{Action, Node, check};
use fuyu_plugin::Failure;
use fuyu_system_base::timer::{Now, TimerV1};
use serde_json::json;
use world::{DAY, HOUR, NOON, TODAY, World, midnight_now, page, session, sync_now};

fn select_provider(fake: &mut fuyu_plugin::fake::Fake<AgentHistory>, provider: &str) {
    let act = UserAct {
        action: Action::of(&Act::Provider),
        list: None,
        row: None,
        value: Some(provider.into()),
    };
    fake.act(&page(), act);
}

#[test]
fn coalesces_pushes_writes_once_per_day_and_deduplicates() {
    let world = World::new();
    let mut fake = world.fake().start();
    let list = vec![session("a", NOON - 60_000), session("b", NOON - 30_000)];
    assert_eq!(fake.emit(AgentsV1::sessions(), &list), 1);
    assert_eq!(fake.emit(AgentsV1::sessions(), &list), 1);
    assert_eq!(world.timer.set_for("sync"), Some(3_000));
    sync_now(&mut fake);

    let file = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("day file");
    let lines: Vec<&str> = file.trim().split('\n').collect();
    assert_eq!(lines.len(), 2);

    let mut updated = session("a", NOON);
    updated.status = Status::Working;
    fake.emit(AgentsV1::sessions(), &vec![updated, session("b", NOON - 30_000)]);
    sync_now(&mut fake);

    let file = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("day file");
    let lines: Vec<serde_json::Value> = file
        .trim()
        .split('\n')
        .map(|line| serde_json::from_str(line).expect("json"))
        .collect();
    assert_eq!(lines.len(), 2);
    let a = lines.iter().find(|item| item["sessionId"] == "a").expect("a");
    assert_eq!(a["phase"], "working");
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 2);
}

#[test]
fn records_across_midnight_land_in_separate_day_files_and_update_group_titles() {
    let before_midnight = NOON + 11 * HOUR + 59 * 60_000 + 30_000;
    let world = World::new();
    let mut fake = world.fake().at(before_midnight).start();
    fake.emit(AgentsV1::sessions(), &vec![session("a", before_midnight)]);
    sync_now(&mut fake);
    assert!(world.fs.own_text("history/2026-12-17.jsonl").is_some());
    assert!(world.fs.own_text("history/2026-12-18.jsonl").is_none());

    fake.pass(60_000);
    midnight_now(&mut fake);
    let after_midnight = fake.now();
    let mut a_next = session("a", after_midnight);
    a_next.status = Status::Working;
    fake.emit(AgentsV1::sessions(), &vec![a_next, session("b", after_midnight)]);
    sync_now(&mut fake);

    let dec17 = world.fs.own_text("history/2026-12-17.jsonl").expect("17");
    let dec18 = world.fs.own_text("history/2026-12-18.jsonl").expect("18");
    assert!(dec17.contains("\"phase\":\"done\""));
    assert!(dec18.contains("\"phase\":\"working\""));
    assert!(dec18.contains("\"sessionId\":\"b\""));

    let tree = fake.render(&page());
    let json = serde_json::to_string(&tree).expect("tree json");
    assert!(json.contains("\"id\":\"2026-12-18\",\"title\":\"今天\""));
    assert!(json.contains("\"id\":\"2026-12-17\",\"title\":\"昨天\""));
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 3);
}

#[test]
fn scope_settings_skip_excluded_agents_and_remote_sessions() {
    let world = World::new();
    let mut b = session("b", NOON - 20_000);
    b.agent = "codex".to_owned();
    let mut c = session("c", NOON - 10_000);
    c.remote = true;
    world.agents.set_sessions(vec![session("a", NOON - 30_000), b, c]);

    let mut fake = world
        .fake()
        .setting("excludedProviders", json!(["codex"]))
        .setting("includeRemote", false)
        .start();
    sync_now(&mut fake);

    let rows = fake.rows(&page(), LIST, 0, 10);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, format!("{TODAY}:claudeCode:a"));
}

#[test]
fn follow_hidden_skips_unlisted_sessions_by_default_and_records_all_when_off() {
    let world = World::new();
    let mut hidden = session("hidden", NOON - 10_000);
    hidden.agent = "codex".to_owned();
    hidden.listed = false;
    world.agents.set_sessions(vec![session("shown", NOON - 20_000), hidden]);

    let mut fake = world.fake().start();
    sync_now(&mut fake);
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);

    fake.change_settings(BTreeMap::from([("followHidden".to_owned(), json!(false))]));
    sync_now(&mut fake);
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 2);
}

#[test]
fn turning_record_title_off_scrubs_existing_titles_and_omits_new_ones() {
    let world = World::new();
    world.agents.set_sessions(vec![session("a", NOON - 10_000)]);
    let mut fake = world.fake().start();
    sync_now(&mut fake);
    assert!(world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("file").contains("Title a"));

    fake.change_settings(BTreeMap::from([("recordTitle".to_owned(), json!(false))]));
    assert!(!world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("file").contains("Title a"));

    let mut z = session("z", NOON);
    z.title = "Secret prompt".to_owned();
    fake.emit(AgentsV1::sessions(), &vec![z]);
    sync_now(&mut fake);
    let stored = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("file");
    assert!(!stored.contains("Secret prompt"));
    assert!(fake.row_texts(&page(), LIST, 0, 10).iter().any(|t| t == "未命名会话"));
}

#[test]
fn expired_days_are_removed_and_retention_off_clears_all_and_unsubscribes() {
    let world = World::new();
    world.fs.put_own(
        "history/2020-01-01.jsonl",
        r#"{"key":"codex:old","provider":"codex","sessionId":"old","title":"Old","cwd":null,"phase":"done","model":null,"remoteHost":null,"firstSeen":1,"updatedAt":2}"#,
    );
    world.agents.set_sessions(vec![session("a", NOON - 10_000)]);

    let mut fake = world.fake().start();
    sync_now(&mut fake);
    assert!(world.fs.own_text("history/2020-01-01.jsonl").is_none());
    assert!(world.fs.own_text(&format!("history/{TODAY}.jsonl")).is_some());

    fake.change_settings(BTreeMap::from([("retentionDays".to_owned(), json!(0))]));
    assert!(world.fs.own_text(&format!("history/{TODAY}.jsonl")).is_none());
    assert_eq!(fake.emit(AgentsV1::sessions(), &vec![session("x", NOON)]), 0);
    assert!(fake.texts(&page()).iter().any(|text| text.contains("记录已关闭")));

    fake.change_settings(BTreeMap::from([("retentionDays".to_owned(), json!(7))]));
    assert_eq!(fake.emit(AgentsV1::sessions(), &vec![session("y", NOON)]), 1);
}

#[test]
fn expired_records_disappear_without_any_agent_activity() {
    let world = World::new();
    world.agents.set_sessions(vec![session("a", NOON - 1_000)]);
    let mut fake = world.fake().start();
    sync_now(&mut fake);
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);

    world.agents.set_sessions(Vec::new());
    fake.pass(10 * DAY);
    fake.show(&page());
    assert!(fake.rows(&page(), LIST, 0, 10).is_empty());
    assert!(world.fs.own_text(&format!("history/{TODAY}.jsonl")).is_none());
}

#[test]
fn change_arriving_while_sync_is_in_flight_is_picked_up() {
    let world = World::new();
    let mut fake = fuyu_plugin::fake::Fake::<AgentHistory>::new()
        .manifest(world::CARGO)
        .at(NOON)
        .utc_offset(480)
        .serve::<fuyu_system_data::fs::FsV1>(world.fs.clone())
        .serve::<fuyu_system_legacy::LegacyV1>(world.legacy.clone())
        .start();
    let syncs_set = |fake: &fuyu_plugin::fake::Fake<AgentHistory>| {
        fake.calls().iter().filter(|call| call.service == "timer/v1" && call.method == "after" && call.body["id"] == "sync").count()
    };

    sync_now(&mut fake);
    let call_id = fake
        .calls()
        .iter()
        .find(|call| call.service == "agents/v1" && call.method == "sessions")
        .expect("in-flight sessions call")
        .id;

    fake.emit(AgentsV1::sessions(), &vec![session("fresh", NOON)]);
    let set_before = syncs_set(&fake);
    fake.reply(call_id, &Vec::<Session>::new());
    assert!(fake.rows(&page(), LIST, 0, 10).is_empty());
    assert_eq!(syncs_set(&fake), set_before + 1);

    sync_now(&mut fake);
    let rows = fake.rows(&page(), LIST, 0, 10);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, format!("{TODAY}:claudeCode:fresh"));
}

#[test]
fn empty_title_and_folder_do_not_overwrite_recorded_values() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.emit(AgentsV1::sessions(), &vec![session("a", NOON - 2_000)]);
    sync_now(&mut fake);

    let mut sparse = session("a", NOON - 1_000);
    sparse.title.clear();
    sparse.folder.clear();
    fake.emit(AgentsV1::sessions(), &vec![sparse]);
    sync_now(&mut fake);

    let stored = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("file");
    let line: serde_json::Value = serde_json::from_str(stored.trim()).expect("json");
    assert_eq!(line["title"], "Title a");
    assert_eq!(line["cwd"], "/work/app");
    assert_eq!(line["updatedAt"], NOON - 1_000);
}

#[test]
fn skips_sessions_without_updated_ms_or_older_than_retention() {
    let world = World::new();
    let zero = session("zero", 0);
    let old = session("old", NOON - 10 * DAY);
    let recent = session("ok", NOON - HOUR);
    world.agents.set_sessions(vec![zero, old, recent]);
    let mut fake = world.fake().start();
    sync_now(&mut fake);

    let rows = fake.rows(&page(), LIST, 0, 10);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, format!("{TODAY}:claudeCode:ok"));
}

#[test]
fn focus_uses_agents_open_falls_back_to_terminals_and_reports_miss_or_fail() {
    let world = World::new();
    world.agents.set_sessions(vec![session("a", NOON - 1_000)]);
    let mut fake = world.fake().start();
    sync_now(&mut fake);
    let row_id = format!("{TODAY}:claudeCode:a");

    world.agents.set_open(Ok(Landed { reach: Reach::Session, ..Landed::default() }));
    fake.tap(&page(), &row_id);
    assert_eq!(world.agents.opened().len(), 1);
    assert!(world.terminals.jumped().is_empty());
    assert!(!fake.texts(&page()).iter().any(|t| t.contains("不在打开状态")));

    world.agents.set_open(Ok(Landed::default()));
    world.terminals.answer(Landed { reach: Reach::Window, ..Landed::default() });
    fake.tap(&page(), &row_id);
    assert_eq!(world.terminals.jumped().len(), 1);
    assert!(!fake.texts(&page()).iter().any(|t| t.contains("不在打开状态")));

    world.terminals.answer(Landed::default());
    fake.tap(&page(), &row_id);
    assert!(fake.texts(&page()).iter().any(|t| t.contains("不在打开状态")));

    world.agents.set_open(Err(Failure::new("boom", "failed")));
    fake.tap(&page(), &row_id);
    assert!(fake.texts(&page()).iter().any(|t| t.contains("没能跳到这个会话")));

    world.agents.set_open(Ok(Landed { reach: Reach::Session, ..Landed::default() }));
    fake.tap(&page(), &row_id);
    assert!(!fake.texts(&page()).iter().any(|t| t.contains("没能跳到这个会话")));
}

#[test]
fn search_and_agent_filter_work_and_filter_resets_when_provider_disappears() {
    let world = World::new();
    let mut codex = session("c1", NOON - 1_000);
    codex.agent = "codex".to_owned();
    codex.title = "Fix export".to_owned();
    codex.folder = "/work/tools".to_owned();
    let mut claude = session("k1", NOON - 2_000);
    claude.title = "Dark mode".to_owned();
    claude.folder = "/work/web".to_owned();

    let mut fake = world.fake().start();
    fake.emit(AgentsV1::sessions(), &vec![codex, claude]);
    sync_now(&mut fake);

    fake.type_into(&page(), SEARCH_INPUT, "export");
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);
    fake.click(&page(), "清空搜索");
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 2);

    select_provider(&mut fake, "codex");
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);

    let mut old_codex = session("old-codex", NOON - 5 * DAY);
    old_codex.agent = "codex".to_owned();
    fake.emit(AgentsV1::sessions(), &vec![old_codex]);
    sync_now(&mut fake);

    fake.pass(4 * DAY);
    fake.change_settings(BTreeMap::from([("retentionDays".to_owned(), json!(3))]));
    let mut claude_new = session("k2", fake.now());
    claude_new.title = "Fresh claude".to_owned();
    fake.emit(AgentsV1::sessions(), &vec![claude_new]);
    sync_now(&mut fake);
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);
    assert!(fake.row_texts(&page(), LIST, 0, 10).iter().any(|t| t == "Fresh claude"));
}

#[test]
fn english_locale_and_settings_button_work() {
    let world = World::new();
    let mut fake = world.fake().locale("en").start();
    assert!(fake.texts(&page()).iter().any(|t| t.contains("No sessions recorded yet")));

    fake.emit(AgentsV1::sessions(), &vec![session("one", NOON - 1_000)]);
    sync_now(&mut fake);
    let tree = serde_json::to_string(&fake.render(&page())).expect("json");
    assert!(tree.contains("Today"));
    assert!(tree.contains("1 session"));

    fake.emit(AgentsV1::sessions(), &vec![session("one", NOON - 1_000), session("two", NOON - 500)]);
    sync_now(&mut fake);
    let tree = serde_json::to_string(&fake.render(&page())).expect("json");
    assert!(tree.contains("2 sessions"));

    fake.type_into(&page(), SEARCH_INPUT, "no-such-session");
    assert!(fake.texts(&page()).iter().any(|t| t == "Nothing matches"));

    fake.click(&page(), "Settings");
    assert_eq!(world.island.settings_asked(), vec![""]);
}

#[test]
fn narrow_window_renders_valid_tree() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.emit(AgentsV1::sessions(), &vec![session("a", NOON - 1_000)]);
    sync_now(&mut fake);

    fake.send(Inbound::Render {
        id: 999,
        surface: page(),
        frame: Frame {
            width: 300,
            height: 360,
            dark: true,
        },
    });
    let tree: Node = fake.render(&page());
    assert!(check(&tree).is_ok());
}

#[test]
fn timezone_change_rearms_midnight_and_updates_grouping() {
    let world = World::new();
    let at = NOON + 11 * HOUR + 30 * 60_000;
    let mut fake = world.fake().at(at).utc_offset(480).start();
    fake.emit(AgentsV1::sessions(), &vec![session("a", at)]);
    sync_now(&mut fake);
    let before = serde_json::to_string(&fake.render(&page())).expect("json");
    assert!(before.contains("\"id\":\"2026-12-17\",\"title\":\"今天\""));

    fake.emit(
        TimerV1::clock(),
        &Now {
            unix_ms: at as i64,
            utc_offset_minutes: 540,
        },
    );
    let after = serde_json::to_string(&fake.render(&page())).expect("json");
    assert!(after.contains("\"id\":\"2026-12-17\",\"title\":\"昨天\""));
    assert!(world.timer.set_ids().contains(&"midnight".to_owned()));
}

#[test]
fn invalid_retention_setting_pauses_recording_and_keeps_old_files() {
    let world = World::new();
    world.fs.put_own(
        "history/2026-11-27.jsonl",
        r#"{"key":"codex:old","provider":"codex","sessionId":"old","title":"Old","cwd":null,"phase":"done","model":null,"remoteHost":null,"firstSeen":1,"updatedAt":2}"#,
    );
    world.agents.set_sessions(vec![session("new", NOON)]);

    let mut fake = world.fake().setting("retentionDays", 365).start();
    sync_now(&mut fake);

    assert!(world.fs.own_text("history/2026-11-27.jsonl").is_some());
    assert!(world.fs.own_text(&format!("history/{TODAY}.jsonl")).is_none());
    assert!(fake.texts(&page()).iter().any(|t| t.contains("设置读不出来")));
}

#[test]
fn remote_session_without_host_and_unknown_provider_display_cleanly() {
    let world = World::new();
    let mut remote = session("r1", NOON - 1_000);
    remote.agent = "customAgent".to_owned();
    remote.remote = true;
    world.agents.set_sessions(vec![remote]);

    let mut fake = world.fake().start();
    sync_now(&mut fake);
    let texts = fake.row_texts(&page(), LIST, 0, 10);
    assert!(texts.iter().any(|t| t == "customAgent"));
    assert!(texts.iter().any(|t| t == "远程"));
}

#[test]
fn sync_error_from_agents_is_silent_and_recovers_on_next_sync() {
    let world = World::new();
    world.agents.set_sessions_error(Some(Failure::new("not-ready", "agents off")));
    let mut fake = world.fake().start();
    sync_now(&mut fake);
    assert!(fake.rows(&page(), LIST, 0, 10).is_empty());
    assert!(!fake.texts(&page()).iter().any(|t| t.contains("agents off")));

    world.agents.set_sessions_error(None);
    world.agents.set_sessions(vec![session("ok", NOON)]);
    fake.emit(AgentsV1::sessions(), &vec![session("ok", NOON)]);
    sync_now(&mut fake);
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);
}

#[test]
fn every_state_of_the_page_passes_the_shared_checks() {
    for locale in LOCALES {
        let world = World::new();
        let mut fake = world.fake().locale(locale).start();
        fake.audit(&page());
        fake.emit(AgentsV1::sessions(), &vec![session("a", NOON - 1_000), session("b", NOON - 2_000)]);
        sync_now(&mut fake);
        fake.audit(&page());
        fake.type_into(&page(), SEARCH_INPUT, "no such session");
        fake.audit(&page());

        let world = World::new();
        world.fs.fail_list(Some(Failure::new("io", "disk busy")));
        let mut broken = world.fake().locale(locale).start();
        broken.audit(&page());

        let world = World::new();
        let mut paused = world.fake().locale(locale).setting("retentionDays", "soon").start();
        paused.audit(&page());
    }
}
