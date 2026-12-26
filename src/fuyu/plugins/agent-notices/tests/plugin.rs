use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

use agent_notices::packs::resolve_sound_file;
use agent_notices::sounds::SoundEvent;
use agent_notices::{
    Act, AgentNotices, BANNER_SLOT, PREVIEW_PAGE, RECENT_PAGE, SOUNDS_PAGE, TEST_BANNER_SLOT,
};
use fuyu_contracts_agents::{
    Session, Status,
    agents::{Agents, AgentsV1, Key},
    jump::{FakeTerminals, Landed, Reach, TerminalsV1, Why},
};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{
    BoxFuture, Caller, Frame, Inbound, Outbound, PROTOCOL, Point, Start, UserAct, raw,
};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::{Action, Node, check};
use fuyu_plugin::{Closed, Failure, Plugin, Runtime, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, Now, TURN_BYTES, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_desktop::windows::{Bounds, FakeWindows, Window, WindowsV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_sound::audio::{AudioV1, FakeAudio};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");
const START_MS: u64 = 1_800_000_000_000;

struct FakeAgents {
    sessions: Mutex<Vec<Session>>,
    opened: Mutex<Vec<Key>>,
    fail: Mutex<Option<String>>,
    landed: Mutex<Landed>,
}

impl Default for FakeAgents {
    fn default() -> Self {
        Self {
            sessions: Mutex::default(),
            opened: Mutex::default(),
            fail: Mutex::default(),
            landed: Mutex::new(Landed {
                reach: Reach::Session,
                app: "Windows Terminal".to_owned(),
                why: None,
                extension: String::new(),
            }),
        }
    }
}

impl FakeAgents {
    fn set(&self, list: Vec<Session>) {
        *self.sessions.lock().unwrap_or_else(PoisonError::into_inner) = list;
    }

    fn set_error(&self, message: Option<&str>) {
        *self.fail.lock().unwrap_or_else(PoisonError::into_inner) = message.map(str::to_owned);
    }

    fn set_landed(&self, landed: Landed) {
        *self.landed.lock().unwrap_or_else(PoisonError::into_inner) = landed;
    }

    fn opened(&self) -> Vec<Key> {
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Agents for FakeAgents {
    fn sessions(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Session>, Failure>> {
        if let Some(msg) = self
            .fail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Box::pin(std::future::ready(Err(Failure::new("unavailable", msg))));
        }
        let list = self
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Box::pin(std::future::ready(Ok(list)))
    }

    fn open(&self, _: Caller, key: Key) -> BoxFuture<'_, Result<Landed, Failure>> {
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(key);
        let landed = self
            .landed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Box::pin(std::future::ready(Ok(landed)))
    }
}

struct World {
    agents: Arc<FakeAgents>,
    terminals: Arc<FakeTerminals>,
    island: Arc<FakeIsland>,
    audio: Arc<FakeAudio>,
    fs: Arc<FakeFs>,
    timer: Arc<FakeTimer>,
    windows: Arc<FakeWindows>,
    shell: Arc<FakeShellIntegration>,
    legacy: Arc<FakeLegacy>,
}

impl World {
    fn new() -> Self {
        Self {
            agents: Arc::new(FakeAgents::default()),
            terminals: Arc::new(FakeTerminals::default()),
            island: Arc::new(FakeIsland::default()),
            audio: Arc::new(FakeAudio::default()),
            fs: Arc::new(FakeFs::default()),
            timer: Arc::new(FakeTimer::default()),
            windows: Arc::new(FakeWindows::default()),
            shell: Arc::new(FakeShellIntegration::default()),
            legacy: Arc::new(FakeLegacy::default()),
        }
    }

    fn fake(&self) -> Fake<AgentNotices> {
        Fake::<AgentNotices>::new()
            .manifest(CARGO)
            .at(START_MS)
            .serve::<AgentsV1>(self.agents.clone())
            .serve::<TerminalsV1>(self.terminals.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<AudioV1>(self.audio.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<WindowsV1>(self.windows.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }

    fn push_sessions(&self, fake: &mut Fake<AgentNotices>, list: Vec<Session>) {
        self.agents.set(list.clone());
        fake.emit(AgentsV1::sessions(), &list);
    }
}

fn session(id: &str, status: Status, detail: &str, updated_ms: u64) -> Session {
    Session {
        id: id.to_owned(),
        agent: "claudeCode".to_owned(),
        title: format!("Task {id}"),
        folder: "/projects/fuyu".to_owned(),
        status,
        detail: detail.to_owned(),
        started_ms: START_MS - 30_000,
        updated_ms,
        turn_ms: START_MS - 20_000,
        last_prompt: "Run checks".to_owned(),
        listed: true,
        unseen: true,
        ..Session::default()
    }
}

fn poll_ready<T>(fut: impl Future<Output = T>) -> T {
    match pin!(fut).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("expected immediate ready"),
    }
}

fn has_button(node: &Node, label: &str) -> bool {
    match node {
        Node::Button(btn) => btn.label == label || btn.name == label,
        Node::Stack(stack) => stack.children.iter().any(|child| has_button(child, label)),
        _ => false,
    }
}

fn has_list(node: &Node) -> bool {
    match node {
        Node::List(_) => true,
        Node::Stack(stack) => stack.children.iter().any(has_list),
        _ => false,
    }
}

fn answer_stub_calls(rt: &mut Runtime<AgentNotices>, outs: Vec<Outbound>, init_sessions: &[Session]) {
    let mut replies = Vec::new();
    for out in outs {
        if let Outbound::Call {
            id,
            service,
            method,
            ..
        } = out
        {
            let body = match (service.as_str(), method.as_str()) {
                ("agents/v1", "sessions") => raw(&init_sessions.to_vec()).expect("sessions"),
                ("terminals/v1", "in_front") => raw(&Vec::<String>::new()).expect("front"),
                ("timer/v1", "cancel") => raw(&false).expect("cancel"),
                ("fs/v1", "list") => {
                    replies.push(Ok(Inbound::Failed {
                        id,
                        failure: Failure::new(Failure::NOT_FOUND, "missing"),
                    }));
                    continue;
                }
                _ => raw(&()).expect("unit"),
            };
            replies.push(Ok(Inbound::Done { id, body }));
        }
    }
    if !replies.is_empty() {
        let next = rt.turn(replies);
        if next.iter().any(|o| matches!(o, Outbound::Call { .. })) {
            answer_stub_calls(rt, next, init_sessions);
        }
    }
}

#[test]
fn texts_match_and_both_locales_render_all_surfaces() {
    assert_texts(AgentNotices::TEXT);
    for locale in ["zh-CN", "en"] {
        let world = World::new();
        let mut fake = world.fake().locale(locale).start();
        for surface in [
            Surface::page(RECENT_PAGE),
            Surface::new(Point::Settings, PREVIEW_PAGE),
            Surface::new(Point::Settings, SOUNDS_PAGE),
        ] {
            fake.audit(&surface);
        }
    }
}

#[test]
fn startup_is_silent_marks_existing_known_and_restarting_never_realerts_old_sessions() {
    let world = World::new();
    let old_done = Session {
        turn_ms: START_MS - 120_000,
        updated_ms: START_MS - 90_000,
        ..session("old", Status::Done, "done earlier", START_MS - 90_000)
    };
    let busy = session("busy", Status::Working, "Bash cargo check", START_MS - 5_000);
    let waiting = session("wait", Status::Waiting, "Bash rm -rf tmp", START_MS - 2_000);
    world
        .agents
        .set(vec![old_done, busy.clone(), waiting.clone()]);

    let mut fake = world
        .fake()
        .setting("agentAlertStarted", "newSession")
        .start();
    assert!(world.audio.playing().is_empty());
    let banner = fake
        .banner(BANNER_SLOT)
        .expect("waiting session announced on first start");
    assert!(banner.title.contains("等你确认"));
    assert!(banner.body.contains("Task wait"));

    let saved = fake.stop();
    let mut reloaded = world
        .fake()
        .setting("agentAlertStarted", "newSession")
        .state(saved)
        .start();
    assert!(reloaded.banner(BANNER_SLOT).is_none());
    assert!(world.audio.playing().is_empty());

    world.push_sessions(
        &mut reloaded,
        vec![
            session("old", Status::Working, "next turn", START_MS + 1_000),
            busy,
            waiting,
        ],
    );
    assert!(reloaded.banner(BANNER_SLOT).is_none());
    assert_eq!(world.audio.playing(), ["agent-ack"]);
}

#[test]
fn completed_failed_approval_and_question_have_separate_switches_and_question_headline() {
    let world = World::new();
    world.agents.set(vec![
        session("a", Status::Working, "", START_MS),
        session("q", Status::Working, "", START_MS),
        session("d", Status::Working, "", START_MS),
    ]);
    let mut fake = world.fake().setting("agentAlertApproval", false).start();

    world.push_sessions(
        &mut fake,
        vec![
            session("a", Status::Waiting, "Bash cargo test", START_MS + 1_000),
            session(
                "q",
                Status::Waiting,
                "AskUserQuestion 预览放顶部还是侧栏？",
                START_MS + 1_000,
            ),
            session("d", Status::Working, "", START_MS),
        ],
    );
    let banner = fake.banner(BANNER_SLOT).expect("question banner");
    assert_eq!(banner.title, "Claude Code · 等你回答");
    assert!(banner.body.contains("预览放顶部还是侧栏？"));
    assert!(!banner.body.contains("AskUserQuestion"));
    assert!(!banner.body.contains("Task d"));
    assert_eq!(world.audio.playing(), ["agent-approval"]);

    world.push_sessions(
        &mut fake,
        vec![
            session("a", Status::Working, "", START_MS + 2_000),
            session("q", Status::Working, "", START_MS + 2_000),
            session("d", Status::Failed, "Error: build failed", START_MS + 2_000),
        ],
    );
    let failed_banner = fake.banner(BANNER_SLOT).expect("failed banner");
    assert_eq!(failed_banner.title, "Claude Code · 出错了");

    world.push_sessions(
        &mut fake,
        vec![
            session("a", Status::Done, "All tests passed", START_MS + 3_000),
            session("q", Status::Working, "", START_MS + 2_000),
            session("d", Status::Failed, "Error: build failed", START_MS + 2_000),
        ],
    );
    let stacked = fake.banner(BANNER_SLOT).expect("stacked banner");
    assert_eq!(stacked.title, "Claude Code · 出错了（1/2）");
}

#[test]
fn front_session_is_suppressed_unless_shared_and_switching_window_clears_until_seen_banner() {
    let world = World::new();
    world.agents.set(vec![
        session("a", Status::Working, "", START_MS),
        session("b", Status::Working, "", START_MS),
    ]);
    world.terminals.set_front(vec!["a".to_owned()]);
    let mut fake = world
        .fake()
        .setting("soundQuietWhenInFront", true)
        .start();

    world.push_sessions(
        &mut fake,
        vec![
            session("a", Status::Done, "done in front", START_MS + 1_000),
            session("b", Status::Working, "", START_MS),
        ],
    );
    assert!(fake.banner(BANNER_SLOT).is_none());
    assert!(world.audio.playing().is_empty());

    world
        .terminals
        .set_front(vec!["a".to_owned(), "b".to_owned()]);
    world.push_sessions(
        &mut fake,
        vec![
            session("a", Status::Done, "done in front", START_MS + 1_000),
            session(
                "b",
                Status::Failed,
                "crash in shared terminal",
                START_MS + 2_000,
            ),
        ],
    );
    assert!(fake.banner(BANNER_SLOT).is_some());

    fake.pass(3_000);
    world.terminals.set_front(vec!["b".to_owned()]);
    let win = Window {
        id: 42,
        title: "Terminal".to_owned(),
        app: None,
        pid: 100,
        bounds: Bounds::default(),
        minimized: false,
        maximized: false,
    };
    fake.emit(WindowsV1::front(), &Some(win));
    assert!(fake.banner(BANNER_SLOT).is_none());
}

#[test]
fn clicking_banner_commands_and_recent_notices_recall_without_readding() {
    let world = World::new();
    world
        .agents
        .set(vec![session("s1", Status::Working, "", START_MS)]);
    let mut fake = world.fake().start();

    world.push_sessions(
        &mut fake,
        vec![session("s1", Status::Done, "Summary ready", START_MS + 1_000)],
    );
    assert!(fake.banner(BANNER_SLOT).is_some());

    fake.command("dismiss");
    assert!(fake.banner(BANNER_SLOT).is_none());
    fake.command("recent");
    assert_eq!(world.island.asked(), [Some(RECENT_PAGE.to_owned())]);

    let recent_page = Surface::page(RECENT_PAGE);
    let texts = fake.texts(&recent_page);
    assert!(texts.iter().any(|t| t.contains("Task s1")));

    world.agents.set_landed(Landed {
        reach: Reach::Nowhere,
        app: String::new(),
        why: Some(Why::NotRunning),
        extension: String::new(),
    });
    fake.click(&recent_page, "切到会话窗口");
    assert_eq!(
        world.agents.opened(),
        [Key {
            agent: "claudeCode".to_owned(),
            id: "s1".to_owned()
        }]
    );
    assert!(fake.plugin().recent.is_empty());
    assert!(fake.banner(BANNER_SLOT).is_some());
    assert!(
        fake.texts(&recent_page)
            .iter()
            .any(|t| t.contains("没找到正在运行的桌面应用"))
    );

    fake.close_banner(BANNER_SLOT, Closed::Dismissed);
    assert!(fake.plugin().recent.is_empty());

    world.push_sessions(
        &mut fake,
        vec![session("s2", Status::Waiting, "Bash echo hi", START_MS + 5_000)],
    );
    let banner_surface = Surface::new(Point::Banner, BANNER_SLOT);
    fake.click(&banner_surface, "查看会话");
    assert!(fake.banner(BANNER_SLOT).is_none());
    assert_eq!(world.agents.opened().len(), 2);
}

#[test]
fn repeat_waiting_reminder_and_five_minute_idle_sound_fire_on_due_timers() {
    let world = World::new();
    world.agents.set(vec![
        session("w", Status::Working, "", START_MS),
        session("fin", Status::Working, "", START_MS),
    ]);
    let mut fake = world.fake().setting("agentRemindSeconds", 60).start();

    world.push_sessions(
        &mut fake,
        vec![
            session("w", Status::Waiting, "Bash git push", START_MS + 1_000),
            session("fin", Status::Done, "Completed work", START_MS + 1_000),
        ],
    );
    fake.close_banner(BANNER_SLOT, Closed::Dismissed);
    fake.close_banner(BANNER_SLOT, Closed::Dismissed);
    assert!(fake.banner(BANNER_SLOT).is_none());

    fake.pass(60_000);
    fake.emit(
        TimerV1::due(),
        &Due {
            id: "remind".to_owned(),
            seq: 1,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    let reminded = fake.banner(BANNER_SLOT).expect("reminded banner");
    assert!(reminded.title.contains("还在等你，已经 1 分钟"));

    fake.pass(4 * 60_000 + 1_000);
    fake.emit(
        TimerV1::due(),
        &Due {
            id: "idle".to_owned(),
            seq: 2,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert!(world.audio.playing().contains(&"agent-idle".to_owned()));

    fake.emit(
        TimerV1::clock(),
        &Now {
            unix_ms: (START_MS + 310_000) as i64,
            utc_offset_minutes: -300,
        },
    );
}

#[test]
fn narrow_window_switches_layout_and_empty_and_error_states_render() {
    let world = World::new();
    world.agents.set_error(Some("service offline"));
    let mut fake = world.fake().start();
    let page = Surface::page(RECENT_PAGE);
    assert!(
        fake.texts(&page)
            .iter()
            .any(|t| t.contains("service offline"))
    );

    world.agents.set_error(None);
    world
        .agents
        .set(vec![session("n1", Status::Working, "", START_MS)]);
    fake.click(&page, "重试");
    assert!(
        fake.texts(&page)
            .iter()
            .any(|t| t.contains("还没有刚收起的提醒"))
    );

    world.push_sessions(
        &mut fake,
        vec![session(
            "n1",
            Status::Done,
            "Finished wide test",
            START_MS + 2_000,
        )],
    );
    fake.close_banner(BANNER_SLOT, Closed::Expired);
    let wide_node = fake.render(&page);
    assert_eq!(check(&wide_node), Ok(()));
    assert!(has_list(&wide_node));
    assert!(!has_button(&wide_node, "返回列表"));
    fake.tap(&page, "claudeCode:n1");
    assert_eq!(fake.plugin().viewing.as_deref(), Some("claudeCode:n1"));

    let init_list = vec![session("n1", Status::Working, "", START_MS)];
    let mut rt = Runtime::<AgentNotices>::default();
    rt.set_clock(START_MS);
    let outs = rt.turn(vec![Ok(Inbound::Start(Box::new(Start {
        id: 1,
        protocol: PROTOCOL,
        settings: [
            ("agentAlertCompleted".to_owned(), json!(true)),
            ("agentNoticeRecentBar".to_owned(), json!(true)),
            ("agentNoticeRecentLimit".to_owned(), json!(5)),
        ]
        .into_iter()
        .collect(),
        state: Some(json!({"migrated": true}).to_string().into_boxed_str()).and_then(|s| serde_json::value::RawValue::from_string(s.into_string()).ok()),
        memory: None,
        locale: "zh-CN".to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    })))]);
    let agents_watch = outs
        .iter()
        .find_map(|o| match o {
            Outbound::Watch {
                id,
                service,
                signal,
                ..
            } if service == "agents/v1" && signal == "sessions" => Some(*id),
            _ => None,
        })
        .expect("agents watch");
    answer_stub_calls(&mut rt, outs, &init_list);

    let done_list = vec![session(
        "n1",
        Status::Done,
        "Finished narrow test",
        START_MS + 3_000,
    )];
    let sig_outs = rt.turn(vec![Ok(Inbound::Signal {
        watch: agents_watch,
        seq: 10,
        body: raw(&done_list).expect("done signal"),
    })]);
    answer_stub_calls(&mut rt, sig_outs, &done_list);

    let close_outs = rt.turn(vec![Ok(Inbound::Closed {
        surface: Surface::new(Point::Banner, BANNER_SLOT),
        why: Closed::Expired,
    })]);
    answer_stub_calls(&mut rt, close_outs, &done_list);
    assert_eq!(rt.plugin().recent.len(), 1);
    assert!(rt.plugin().viewing.is_none());

    let narrow_frame = Frame {
        width: 320,
        height: 360,
        dark: true,
    };
    let render_narrow = |rt: &mut Runtime<AgentNotices>, req_id: u64| -> Node {
        let outs = rt.turn(vec![Ok(Inbound::Render {
            id: req_id,
            surface: page.clone(),
            frame: narrow_frame,
        })]);
        outs.into_iter()
            .find_map(|out| match out {
                Outbound::Done { id, body } if id == req_id => {
                    serde_json::from_str(body.get()).ok()
                }
                _ => None,
            })
            .expect("narrow render")
    };

    let narrow_list = render_narrow(&mut rt, 20);
    assert_eq!(check(&narrow_list), Ok(()));
    assert!(has_list(&narrow_list));
    assert!(!has_button(&narrow_list, "返回列表"));

    let _ = rt.turn(vec![Ok(Inbound::Act {
        seq: 21,
        surface: page.clone(),
        act: UserAct {
            action: Action::of(&Act::SelectRecent("claudeCode:n1".to_owned())),
            ..UserAct::default()
        },
    })]);
    let narrow_detail = render_narrow(&mut rt, 22);
    assert_eq!(check(&narrow_detail), Ok(()));
    assert!(!has_list(&narrow_detail));
    assert!(has_button(&narrow_detail, "返回列表"));

    let _ = rt.turn(vec![Ok(Inbound::Act {
        seq: 23,
        surface: page,
        act: UserAct {
            action: Action::of(&Act::BackToList),
            ..UserAct::default()
        },
    })]);
    assert!(rt.plugin().viewing.is_none());
}

#[test]
fn preview_page_switches_events_and_try_on_island_pops_temporary_test_banner() {
    let world = World::new();
    let mut fake = world.fake().start();
    let preview = Surface::new(Point::Settings, PREVIEW_PAGE);

    for ev in [
        "approval", "question", "yourTurn", "done", "failed", "started", "stack",
    ] {
        fake.act(
            &preview,
            UserAct {
                action: Action::of(&Act::PickPreview),
                value: Some(json!([ev])),
                ..UserAct::default()
            },
        );
        let tree = fake.render(&preview);
        assert_eq!(check(&tree), Ok(()));
    }

    fake.act(
        &preview,
        UserAct {
            action: Action::of(&Act::PickPreview),
            value: Some(json!(["started"])),
            ..UserAct::default()
        },
    );
    fake.click(&preview, "在岛上试一下");
    assert!(fake.banner(TEST_BANNER_SLOT).is_none());
    assert!(
        fake.texts(&preview)
            .iter()
            .any(|t| t.contains("打开对应开关后再试"))
    );

    fake.act(
        &preview,
        UserAct {
            action: Action::of(&Act::PickPreview),
            value: Some(json!(["approval"])),
            ..UserAct::default()
        },
    );
    fake.click(&preview, "在岛上试一下");
    assert!(fake.banner(TEST_BANNER_SLOT).is_some());
    fake.pass(30_000);
    fake.emit(
        TimerV1::due(),
        &Due {
            id: "test".to_owned(),
            seq: 1,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert!(fake.banner(TEST_BANNER_SLOT).is_none());
    assert!(fake.plugin().recent.is_empty());
}

#[test]
fn sound_packs_import_with_pace_audition_fallback_to_builtin_open_folder_and_remove() {
    let world = World::new();
    world.fs.put(
        "/incoming/kalimba-pro/fuyu-sound-pack.json",
        br#"{"name":"Kalimba Pro","author":"Studio","license":"MIT","sounds":{"complete":"done.ogg"}}"#.to_vec(),
    );
    world
        .fs
        .put("/incoming/kalimba-pro/done.ogg", vec![7_u8; TURN_BYTES + 1_024]);

    let mut fake = world.fake().system("macos").start();
    let sounds = Surface::new(Point::Settings, SOUNDS_PAGE);
    fake.show(&sounds);

    fake.fill(&sounds, "import", "/incoming/kalimba-pro");
    assert!(!world.timer.waits().is_empty());
    assert_eq!(fake.plugin().packs.len(), 1);
    let pack = fake.plugin().packs[0].clone();
    let pack_id = pack.id.clone();
    assert_eq!(fake.plugin().pack, pack_id);

    fake.fill(&sounds, "audition:complete", serde_json::Value::Null);
    assert!(world.audio.playing().contains(&"agent-complete".to_owned()));
    assert!(
        world
            .fs
            .file(&format!("data/test-plugin/sound-packs/{pack_id}/complete.ogg"))
            .is_some()
    );

    let mut abs_pack = pack;
    abs_pack.root_dir = "/custom-pack".to_owned();
    world.fs.put("/custom-pack/complete.ogg", vec![1_u8, 2, 3]);
    let custom_resolved = poll_ready(resolve_sound_file(
        world.fs.clone(),
        pack_id.clone(),
        vec![abs_pack.clone()],
        SoundEvent::Complete,
    ));
    assert_eq!(custom_resolved, "/custom-pack/complete.ogg");

    fake.fill(&sounds, "audition:error", serde_json::Value::Null);
    assert!(world.audio.playing().contains(&"agent-error".to_owned()));
    let fallback_resolved = poll_ready(resolve_sound_file(
        world.fs.clone(),
        pack_id.clone(),
        vec![abs_pack],
        SoundEvent::Error,
    ));
    assert_eq!(fallback_resolved, "fuyu:error");

    fake.fill(&sounds, &format!("open:{pack_id}"), serde_json::Value::Null);
    assert_eq!(world.shell.opened().len(), 1);

    fake.fill(
        &sounds,
        &format!("ask-remove:{pack_id}"),
        serde_json::Value::Null,
    );
    assert!(
        fake.texts(&sounds)
            .iter()
            .any(|t| t.contains("Kalimba Pro"))
    );
    fake.click(&sounds, "确认删除");
    assert!(fake.plugin().packs.is_empty());
    assert_eq!(fake.plugin().pack, "builtin");
}
