use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_agents::Session;
use fuyu_contracts_clipboard::{Entry, FakeHistory, HistoryV1, Kind, Picture};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_planner::notes::{FakeNotes, NotesV1};
use fuyu_contracts_planner::todos;
use fuyu_contracts_plugins::commands::Plugin as InstalledPlugin;
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::{Fake, LOCALES};
use fuyu_plugin::api::{Frame, Inbound};
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::Content;
use fuyu_system_base::timer::{After, Cancel, Wait};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_net::http_server::{
    FakeHttpServer, Listen, Listening, Mount, Mounted, Request, Respond, Unmount,
};
use fuyu_system_relay::{FakeRelay, RelayV1};
use local_api::LocalApi;
use local_api::config::LocalApiConfig;
use local_api::services::{
    Commands, CommandsV1, Harness, HarnessV1, HttpServer as SlimHttp, HttpServerV1, Timer, TimerV1,
    Todos, TodosV1,
};
use serde_json::{Value, json};

const CARGO_TOML: &str = include_str!("../Cargo.toml");
const T0: u64 = 1_800_000_000_000;

#[derive(Default)]
struct PaceTimer {
    waits: Mutex<u32>,
}

impl Timer for PaceTimer {
    fn after(&self, _caller: Caller, _req: After) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }

    fn cancel(&self, _caller: Caller, _req: Cancel) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(std::future::ready(Ok(true)))
    }

    fn wait(&self, _caller: Caller, _req: Wait) -> BoxFuture<'_, Result<(), Failure>> {
        *self.waits.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Box::pin(std::future::ready(Ok(())))
    }
}

#[derive(Default)]
struct AllOnCommands;

impl Commands for AllOnCommands {
    fn plugins(&self, _caller: Caller, _: ()) -> BoxFuture<'_, Result<Vec<InstalledPlugin>, Failure>> {
        let list = [
            "@fuyu/todos",
            "@fuyu/notes",
            "@fuyu/clipboard-history",
            "@fuyu/agents",
            "@fuyu/messages",
        ]
        .into_iter()
        .map(|id| InstalledPlugin {
            id: id.into(),
            title: id.into(),
            on: true,
        })
        .collect();
        Box::pin(std::future::ready(Ok(list)))
    }
}

#[derive(Default)]
struct StubTodos;

impl Todos for StubTodos {
    fn list(&self, _: Caller, _: todos::List) -> BoxFuture<'_, Result<Value, Failure>> {
        Box::pin(std::future::ready(Ok(json!({}))))
    }
    fn get(&self, _: Caller, _: todos::Id) -> BoxFuture<'_, Result<Value, Failure>> {
        Box::pin(std::future::ready(Ok(json!({}))))
    }
    fn days(&self, _: Caller, _: todos::Range) -> BoxFuture<'_, Result<Value, Failure>> {
        Box::pin(std::future::ready(Ok(json!([]))))
    }
    fn add(&self, _: Caller, _: todos::Add) -> BoxFuture<'_, Result<Value, Failure>> {
        Box::pin(std::future::ready(Ok(json!({}))))
    }
    fn update(&self, _: Caller, _: todos::Update) -> BoxFuture<'_, Result<Value, Failure>> {
        Box::pin(std::future::ready(Ok(json!({}))))
    }
    fn remove(&self, _: Caller, _: todos::Id) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }
}

#[derive(Default)]
struct StubHarness;

impl Harness for StubHarness {
    fn put(&self, _: Caller, _: Vec<Session>) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }
}

#[derive(Default)]
struct BrokenHttpServer;

impl SlimHttp for BrokenHttpServer {
    fn listen(&self, _: Caller, _: Listen) -> BoxFuture<'_, Result<Listening, Failure>> {
        Box::pin(std::future::ready(Err(Failure::new("busy", "no loopback ports free"))))
    }
    fn mount(&self, _: Caller, _: Mount) -> BoxFuture<'_, Result<Mounted, Failure>> {
        Box::pin(std::future::ready(Err(Failure::new("busy", "not listening"))))
    }
    fn unmount(&self, _: Caller, _: Unmount) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }
    fn close(
        &self,
        _: Caller,
        _: fuyu_system_net::http_server::Close,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }
    fn respond(&self, _: Caller, _: Respond) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }
    fn pending(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Request>, Failure>> {
        Box::pin(std::future::ready(Ok(Vec::new())))
    }
}

#[test]
fn large_clipboard_5000_entries_4mb_text_5mb_image_and_4mb_mcp_file_do_not_crash() {
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs {
        home: Some("C:/Users/big".into()),
        config: Some("C:/Users/big/AppData/Roaming".into()),
        data: Some("C:/Users/big/.fuyu/engine/data/@fuyu/local-api".into()),
        ..Default::default()
    });
    let four_mb_json = format!("{{\"mcpServers\":{},\"pad\":\"{}\"}}", "{}", "x".repeat(4 * 1_024 * 1_024));
    fs.put("C:/Users/big/.claude.json", four_mb_json.into_bytes());

    let history = Arc::new(FakeHistory::default());
    for idx in 0..5_000 {
        let entry = Entry {
            id: format!("item-{idx}"),
            kind: if idx % 10 == 0 { Kind::Image } else { Kind::Text },
            copied_at: idx as i64,
            preview: format!("Preview line {idx}"),
            picture: (idx % 10 == 0).then_some(Picture {
                width: 3_840,
                height: 2_160,
                byte_size: 5 * 1_024 * 1_024,
            }),
            ..Entry::default()
        };
        let body = (idx % 10 != 0).then(|| format!("Entry text payload #{idx}"));
        history.put(entry, body);
    }

    history.put(
        Entry {
            id: "secret-item".into(),
            kind: Kind::Text,
            copied_at: 9_998,
            masked: true,
            preview: "sk-••••".into(),
            ..Entry::default()
        },
        Some("sk-real-secret-never-shown".into()),
    );

    let four_mb_text = "A".repeat(4 * 1_024 * 1_024);
    history.put(
        Entry {
            id: "giant-4mb".into(),
            kind: Kind::Text,
            copied_at: 9_999,
            preview: "A".repeat(180),
            ..Entry::default()
        },
        Some(four_mb_text),
    );

    let five_mb_image = Entry {
        id: "giant-5mb-img".into(),
        kind: Kind::Image,
        copied_at: 10_000,
        preview: "Image 4K".into(),
        picture: Some(Picture {
            width: 4_096,
            height: 4_096,
            byte_size: 5 * 1_024 * 1_024,
        }),
        ..Entry::default()
    };
    history.put(five_mb_image, None);

    let http = Arc::new(FakeHttpServer::default());
    let timer = Arc::new(PaceTimer::default());
    let timer_api: Arc<dyn Timer> = timer.clone();
    let commands_api: Arc<dyn Commands> = Arc::new(AllOnCommands);
    let todos_api: Arc<dyn Todos> = Arc::new(StubTodos);
    let harness_api: Arc<dyn Harness> = Arc::new(StubHarness);

    let mut fake = Fake::<LocalApi>::new()
        .manifest(CARGO_TOML)
        .at(T0)
        .locale("en")
        .setting("allowClipboardRead", true)
        .serve::<FsV1>(fs.clone())
        .serve::<fuyu_system_net::http_server::HttpServerV1>(http.clone())
        .serve::<TimerV1>(timer_api)
        .serve::<ClipboardV1>(Arc::new(FakeClipboard::default()))
        .serve::<ShellIntegrationV1>(Arc::new(FakeShellIntegration::default()))
        .serve::<RelayV1>(Arc::new(FakeRelay::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .serve::<CommandsV1>(commands_api)
        .serve::<TodosV1>(todos_api)
        .serve::<NotesV1>(Arc::new(FakeNotes::default()))
        .serve::<HistoryV1>(history)
        .serve::<HarnessV1>(harness_api)
        .start();

    let cfg: LocalApiConfig =
        serde_json::from_slice(&fs.file("C:/Users/big/.fuyu/local-api.json").unwrap()).unwrap();
    let req = Request {
        id: 1,
        port: 39_271,
        mount: "/v1".into(),
        method: "GET".into(),
        path: "/v1/clipboard".into(),
        query: "limit=50".into(),
        headers: vec![
            ("host".into(), "127.0.0.1:39271".into()),
            ("authorization".into(), format!("Bearer {}", cfg.token)),
        ],
        body: None,
        arrived_ms: T0,
        deadline_ms: T0 + 60_000,
    };
    http.wait_for_answer(req.clone());
    fake.emit(HttpServerV1::request(), &req);

    let answered = http.answered();
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].response.status, 200);
    let body_text = match answered[0].response.body.as_ref().unwrap() {
        Content::Text(txt) => txt,
        other => panic!("unexpected body: {other:?}"),
    };
    let parsed: Value = serde_json::from_str(body_text).unwrap();
    let items = parsed["data"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 50);
    assert_eq!(items[0]["id"], json!("giant-4mb"));
    assert_eq!(items[0]["truncated"], json!(true));
    assert_eq!(items[1]["id"], json!("secret-item"));
    assert_eq!(items[1]["masked"], json!(true));
    assert_eq!(items[1]["text"], json!("sk-••••"));
    assert!(!body_text.contains("sk-real-secret-never-shown"));
    assert!(items.iter().all(|it| it["kind"] == "text"));

    let manage = Surface::new(Point::Settings, "manage");
    let manage_texts = fake.texts(&manage).join("\n");
    assert!(manage_texts.contains("512 KB"));
}

#[test]
fn every_surface_passes_shared_ui_audit_in_both_locales_and_narrow_frames() {
    for locale in LOCALES {
        for system in ["windows", "macos"] {
            let fs = Arc::new(FakeFs::default());
            fs.set_known(KnownDirs {
                home: Some("/Users/dev".into()),
                config: Some("/Users/dev/Library/Application Support".into()),
                data: Some("/Users/dev/.fuyu/engine/data/@fuyu/local-api".into()),
                ..Default::default()
            });
            fs.put("/Users/dev/.claude.json", "{ broken");
            fs.put(
                "/Users/dev/.cursor/mcp.json",
                format!("{{\"pad\":\"{}\"}}", "a".repeat(530 * 1_024)).into_bytes(),
            );

            let http = Arc::new(FakeHttpServer::default());
            let history = Arc::new(FakeHistory::default());
            let clip_id = history.add("echo hello");
            let timer_api: Arc<dyn Timer> = Arc::new(PaceTimer::default());
            let commands_api: Arc<dyn Commands> = Arc::new(AllOnCommands);
            let todos_api: Arc<dyn Todos> = Arc::new(StubTodos);
            let harness_api: Arc<dyn Harness> = Arc::new(StubHarness);

            let mut fake = Fake::<LocalApi>::new()
                .manifest(CARGO_TOML)
                .at(T0)
                .locale(locale)
                .system(system)
                .setting("allowWrite", true)
                .setting("allowNotify", true)
                .setting("allowActivities", true)
                .setting("allowClipboardRead", true)
                .serve::<FsV1>(fs.clone())
                .serve::<fuyu_system_net::http_server::HttpServerV1>(http.clone())
                .serve::<TimerV1>(timer_api)
                .serve::<ClipboardV1>(Arc::new(FakeClipboard::default()))
                .serve::<ShellIntegrationV1>(Arc::new(FakeShellIntegration::default()))
                .serve::<RelayV1>(Arc::new(FakeRelay::default()))
                .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
                .serve::<IslandV1>(Arc::new(FakeIsland::default()))
                .serve::<CommandsV1>(commands_api)
                .serve::<TodosV1>(todos_api)
                .serve::<NotesV1>(Arc::new(FakeNotes::default()))
                .serve::<HistoryV1>(history)
                .serve::<HarnessV1>(harness_api)
                .start();

            let main = Surface::new(Point::IslandPage, "main");
            let manage = Surface::new(Point::Settings, "manage");
            fake.audit(&main);
            fake.audit(&manage);

            let cfg: LocalApiConfig =
                serde_json::from_slice(&fs.file("/Users/dev/.fuyu/local-api.json").unwrap()).unwrap();
            let send = |id: u64, method: &str, path: &str, body: &str, fake: &mut Fake<LocalApi>| {
                let req = Request {
                    id,
                    port: 39_271,
                    mount: "/v1".into(),
                    method: method.into(),
                    path: path.into(),
                    query: String::new(),
                    headers: vec![
                        ("host".into(), "127.0.0.1:39271".into()),
                        ("authorization".into(), format!("Bearer {}", cfg.token)),
                    ],
                    body: Some(Content::Text(body.into())),
                    arrived_ms: T0,
                    deadline_ms: T0 + 60_000,
                };
                http.wait_for_answer(req.clone());
                fake.emit(HttpServerV1::request(), &req);
            };

            send(
                10,
                "POST",
                "/v1/notify",
                r#"{"source":"ci","name":"CI","title":"Build passed","body":"Ready"}"#,
                &mut fake,
            );
            send(
                11,
                "PUT",
                "/v1/activities/act-1",
                r#"{"source":"ci","name":"CI","title":"Deploying","body":"Step 2 of 4","progress":0.5,"state":"waiting","buttons":[{"id":"go","label":"Continue"}]}"#,
                &mut fake,
            );
            send(
                12,
                "PUT",
                "/v1/agent-status/remote-1",
                r#"{"phase":"running","name":"Remote","title":"Refactor","host":"dev-box","agent":"codex"}"#,
                &mut fake,
            );
            send(
                13,
                "POST",
                "/v1/ask",
                r#"{"source":"ci","name":"CI","cwd":"/repo","title":"Ship release?","body":"All checks passed","allowText":true}"#,
                &mut fake,
            );
            send(
                14,
                "POST",
                &format!("/v1/clipboard/{clip_id}"),
                r#"{"action":"copy","source":"ci","name":"CI"}"#,
                &mut fake,
            );

            fake.audit(&main);
            fake.audit(&manage);
            fake.audit(&Surface::new(Point::Collapsed, "activity"));
            fake.audit(&Surface::new(Point::Banner, "notice"));
            fake.audit(&Surface::new(Point::Banner, "activity"));
            fake.audit(&Surface::new(Point::Banner, "ask"));

            fake.send(Inbound::Render {
                id: 9_001,
                surface: main.clone(),
                frame: Frame {
                    width: 300,
                    height: 360,
                    dark: false,
                },
            });
        }

        let broken_http: Arc<dyn SlimHttp> = Arc::new(BrokenHttpServer);
        let timer_api: Arc<dyn Timer> = Arc::new(PaceTimer::default());
        let commands_api: Arc<dyn Commands> = Arc::new(AllOnCommands);
        let todos_api: Arc<dyn Todos> = Arc::new(StubTodos);
        let harness_api: Arc<dyn Harness> = Arc::new(StubHarness);
        let mut failed_fake = Fake::<LocalApi>::new()
            .manifest(CARGO_TOML)
            .at(T0)
            .locale(locale)
            .serve::<FsV1>(Arc::new(FakeFs::default()))
            .serve::<HttpServerV1>(broken_http)
            .serve::<TimerV1>(timer_api)
            .serve::<ClipboardV1>(Arc::new(FakeClipboard::default()))
            .serve::<ShellIntegrationV1>(Arc::new(FakeShellIntegration::default()))
            .serve::<RelayV1>(Arc::new(FakeRelay::default()))
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .serve::<IslandV1>(Arc::new(FakeIsland::default()))
            .serve::<CommandsV1>(commands_api)
            .serve::<TodosV1>(todos_api)
            .serve::<NotesV1>(Arc::new(FakeNotes::default()))
            .serve::<HistoryV1>(Arc::new(FakeHistory::default()))
            .serve::<HarnessV1>(harness_api)
            .start();
        failed_fake.audit(&Surface::new(Point::IslandPage, "main"));
        failed_fake.audit(&Surface::new(Point::Settings, "manage"));
    }
}
