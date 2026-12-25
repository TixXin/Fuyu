mod support;

use std::sync::Arc;

use agent_claude::Claude;
use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::jump::{Landed, Reach, Why};
use fuyu_plugin::Surface;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_desktop::windows::{Bounds, Window, WindowsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Ancestor, FakeRelay, RelayV1, Reply, Told};
use serde_json::json;
use support::{CARGO, World, tool};

fn landed(reach: Reach, why: Option<Why>, extension: &str) -> Landed {
    Landed { reach, why, extension: extension.to_owned(), ..Landed::default() }
}

fn said(world: &mut World, number: u64) -> Option<String> {
    let page = world.page();
    world.fake.toast(&page, &format!("jump-{number}")).map(|toast| toast.text)
}

fn marked(world: &mut World) -> bool {
    world.rows().iter().any(|text| text.contains("没看"))
}

fn front(world: &mut World, id: u64) {
    let window = Window {
        id,
        title: String::new(),
        app: None,
        pid: 1,
        bounds: Bounds::default(),
        minimized: false,
        maximized: false,
    };
    world.fake.emit(WindowsV1::front(), &Some(window));
}

fn finished(world: &mut World) {
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.says("Stop", json!({ "last_assistant_message": "做好了" }));
}

#[test]
fn a_row_goes_to_the_session_with_what_the_hooks_told() {
    let mut world = World::new(None);
    let ancestor = Ancestor { pid: 42, name: "claude.exe".to_owned(), started: Some(7) };
    let env = [("WT_SESSION", "w"), ("SECRET", "no")].map(|(key, value)| (key.to_owned(), value.to_owned()));
    let told = Told {
        channel: "status".to_owned(),
        args: vec!["claudeCode".to_owned()],
        body: json!({ "session_id": "s", "hook_event_name": "UserPromptSubmit", "cwd": "C:/work/app", "prompt": "修一下" })
            .to_string(),
        arrived_ms: 1,
        env: env.into_iter().collect(),
        ancestors: vec![ancestor],
        ..Told::default()
    };
    world.fake.emit(RelayV1::told(), &told);
    let long = format!("开头{}结尾", "中".repeat(300));
    world.says("Stop", json!({ "last_assistant_message": long }));
    let page = world.page();
    world.fake.tap(&page, "s");
    let goto = world.terminals.jumped().pop().expect("jumped");
    assert_eq!((goto.agent.as_str(), goto.session.as_str(), goto.title.as_str()), ("claudeCode", "s", "修一下"));
    assert_eq!(goto.folder, "C:/work/app");
    assert_eq!(goto.host.processes.first().map(|one| (one.pid, one.started)), Some((42, Some(7))));
    assert_eq!(goto.host.env.keys().collect::<Vec<_>>(), ["WT_SESSION"]);
    assert!(goto.reply.ends_with("结尾") && goto.reply.chars().count() == 200);
}

#[test]
fn falling_short_is_said_the_way_the_terminals_plugin_asks() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    let cases = [
        (landed(Reach::Session, None, ""), None),
        (landed(Reach::Window, None, ""), Some("已切到窗口，请选会话")),
        (landed(Reach::Nowhere, None, ""), Some("没找到窗口")),
        (landed(Reach::Nowhere, Some(Why::Ended), ""), Some("没找到窗口：会话可能已经关掉了")),
        (landed(Reach::Nowhere, Some(Why::NotRunning), ""), Some("没找到窗口：应用没开着")),
        (landed(Reach::Window, Some(Why::Refused), ""), Some("系统没让它到前面")),
        (landed(Reach::Window, None, "Cursor"), Some("已切到窗口，请选会话 · 在 Cursor 里装浮屿扩展，才能直接切到那个终端")),
    ];
    let mut number = 0;
    for (answer, words) in cases {
        world.terminals.answer(answer);
        world.click("跳过去");
        number += u64::from(words.is_some());
        let shown = said(&mut world, number);
        assert_eq!(shown.as_deref(), words);
    }
}

#[test]
fn without_the_terminals_plugin_only_a_jump_that_was_asked_for_says_so() {
    let (relay, fs) = (Arc::new(FakeRelay::default()), Arc::new(FakeFs::default()));
    let mut fake = Fake::<Claude>::new().manifest(CARGO).serve::<RelayV1>(relay).serve::<LegacyV1>(Arc::new(FakeLegacy::default())).serve::<FsV1>(fs).start();
    let asked = fuyu_system_relay::Asked {
        id: "1".to_owned(),
        channel: "approval".to_owned(),
        args: vec!["claudeCode".to_owned()],
        body: tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })).to_string(),
        digest: "d".to_owned(),
        ..fuyu_system_relay::Asked::default()
    };
    fake.emit(RelayV1::asked(), &asked);
    let page = Surface::page("sessions");
    let lost = |fake: &mut Fake<Claude>| {
        let calls = fake.calls().iter().filter(|call| call.service == "terminals/v1");
        let id = calls.map(|call| call.id).max().expect("a jump was asked for");
        fake.fail(id, "unavailable", "no terminals plugin");
    };
    fake.click(&page, "跳过去");
    lost(&mut fake);
    assert_eq!(fake.toast(&page, "jump-1").map(|toast| toast.text).as_deref(), Some("「终端和编辑器」没开着"));
    fake.click(&page, "回终端处理");
    lost(&mut fake);
    assert!(fake.toast(&page, "jump-2").is_none());
}

#[test]
fn giving_a_card_back_goes_to_the_session() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    world.terminals.answer(landed(Reach::Window, None, ""));
    world.press("回终端处理");
    assert_eq!(world.terminals.jumped().len(), 1);
    assert!(matches!(world.relay.answered().last().map(|one| &one.reply), Some(Reply::HandBack)));
    let banner = world.fake.banner("jump").map(|banner| banner.title);
    assert_eq!(banner.as_deref(), Some("已切到窗口，请选会话"));
    assert!(world.fake.banner("approval").is_none() && !marked(&mut world));
}

#[test]
fn answering_a_card_stays_where_the_user_is() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    assert!(marked(&mut world));
    world.press("允许");
    assert!(world.terminals.jumped().is_empty() && !marked(&mut world));
}

#[test]
fn a_turn_that_ends_in_the_window_in_front_is_seen() {
    let mut world = World::new(None);
    world.terminals.set_front(vec!["s".to_owned()]);
    finished(&mut world);
    assert!(world.fake.banner("notice").is_none() && !marked(&mut world));
    world.terminals.set_front(vec!["s".to_owned(), "other".to_owned()]);
    world.others.0.lock().expect("others").push(Session { agent: "codex".to_owned(), id: "other".to_owned(), ..Session::default() });
    finished(&mut world);
    assert!(world.fake.banner("notice").is_some() && marked(&mut world), "another session shares the window");
}

#[test]
fn an_unseen_turn_is_seen_once_its_window_comes_to_the_front() {
    let mut world = World::new(None);
    assert_eq!(world.fake.emit(WindowsV1::front(), &None::<Window>), 0, "nothing to look for");
    finished(&mut world);
    assert!(world.fake.banner("notice").is_some() && marked(&mut world));
    front(&mut world, 1);
    assert!(marked(&mut world), "another window");
    world.terminals.set_front(vec!["s".to_owned()]);
    front(&mut world, 1);
    assert!(marked(&mut world), "the same window again");
    front(&mut world, 2);
    assert!(!marked(&mut world));
    assert_eq!(world.fake.emit(WindowsV1::front(), &None::<Window>), 0, "nothing left to look for");
}

#[test]
fn jumping_there_or_a_new_turn_counts_as_seen_and_the_mark_outlives_a_restart() {
    let mut world = World::new(None);
    finished(&mut world);
    world.terminals.answer(landed(Reach::Nowhere, None, ""));
    world.click("跳过去");
    assert!(marked(&mut world), "nothing came forward");
    world.terminals.answer(landed(Reach::Session, None, ""));
    world.click("跳过去");
    assert!(!marked(&mut world));
    finished(&mut world);
    world.says("UserPromptSubmit", json!({ "prompt": "再做" }));
    assert!(!marked(&mut world));
    finished(&mut world);
    let state = world.fake.stop();
    let relay = Arc::new(FakeRelay::default());
    let fake = Fake::<Claude>::new().manifest(CARGO).state(state).serve::<RelayV1>(relay).serve::<LegacyV1>(Arc::new(FakeLegacy::default()));
    let mut fake = fake.serve::<FsV1>(Arc::new(FakeFs::default())).start();
    let page = Surface::page("sessions");
    assert!(fake.row_texts(&page, "sessions", 0, 10).iter().any(|text| text.contains("没看")));
    assert_eq!(fake.emit(WindowsV1::front(), &None::<Window>), 1);
}
