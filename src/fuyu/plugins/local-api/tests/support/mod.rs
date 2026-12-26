use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_agents::Session;
use fuyu_contracts_clipboard::FakeHistory;
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_planner::notes::{FakeNotes, NotesV1};
use fuyu_contracts_planner::todos;
use fuyu_contracts_plugins::commands::Plugin as InstalledPlugin;
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::Content;
use fuyu_system_base::timer::{After, Cancel, Wait};
use fuyu_system_data::fs::{
    At, Contents, Edit, FakeFs, Fs as FullFs, KnownDirs, Put, Read, Stat, Status,
};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_net::http_server::{
    Close, FakeHttpServer, HttpServer, HttpServerV1, Listen, Listening, Mount, Mounted, Request,
    Respond, Response, Unmount,
};
use fuyu_system_relay::{FakeRelay, RelayV1};
use local_api::LocalApi;
use local_api::config::LocalApiConfig;
use local_api::services::{
    Commands, CommandsV1, Fs, FsV1, Harness, HarnessV1, Timer, TimerV1, Todos, TodosV1,
};
use serde_json::{Value, json};

pub const CARGO_TOML: &str = include_str!("../../Cargo.toml");
pub const T0: u64 = 1_800_000_000_000;

#[derive(Default)]
pub struct FaultyFs {
    pub inner: FakeFs,
    fail_writes: Mutex<BTreeSet<String>>,
}

impl FaultyFs {
    pub fn fail_write_at(&self, path: &str, blocked: bool) {
        let mut set = self.fail_writes.lock().unwrap_or_else(PoisonError::into_inner);
        if blocked {
            set.insert(path.to_owned());
        } else {
            set.remove(path);
        }
    }
}

impl Fs for FaultyFs {
    fn read(&self, caller: Caller, req: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        FullFs::read(&self.inner, caller, req)
    }

    fn write(&self, caller: Caller, req: Put) -> BoxFuture<'_, Result<(), Failure>> {
        let blocked = self
            .fail_writes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&req.path);
        if blocked {
            return Box::pin(std::future::ready(Err(Failure::new("io", "disk write denied"))));
        }
        FullFs::write(&self.inner, caller, req)
    }

    fn edit(&self, caller: Caller, req: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        FullFs::edit(&self.inner, caller, req)
    }

    fn undo(&self, caller: Caller, req: At) -> BoxFuture<'_, Result<bool, Failure>> {
        FullFs::undo(&self.inner, caller, req)
    }

    fn stat(&self, caller: Caller, req: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        FullFs::stat(&self.inner, caller, req)
    }

    fn known_dirs(&self, caller: Caller, req: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        FullFs::known_dirs(&self.inner, caller, req)
    }
}

#[derive(Default)]
pub struct FakeTimer {
    waits: Mutex<u32>,
}

impl Timer for FakeTimer {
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
pub struct FakeCommands {
    plugins: Mutex<Vec<InstalledPlugin>>,
}

impl FakeCommands {
    pub fn with_all_on() -> Self {
        let list = [
            "@fuyu/todos",
            "@fuyu/notes",
            "@fuyu/clipboard-history",
            "@fuyu/agents",
            "@fuyu/messages",
        ]
        .into_iter()
        .map(|id| InstalledPlugin::new().with_id(id.into()).with_title(id.into()).with_on(true))
        .collect();
        Self {
            plugins: Mutex::new(list),
        }
    }

    pub fn set_on(&self, id: &str, on: bool) {
        let mut list = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
        for item in list.iter_mut() {
            if item.id == id {
                item.on = on;
            }
        }
    }
}

impl Commands for FakeCommands {
    fn plugins(&self, _caller: Caller, _: ()) -> BoxFuture<'_, Result<Vec<InstalledPlugin>, Failure>> {
        let list = self.plugins.lock().unwrap_or_else(PoisonError::into_inner).clone();
        Box::pin(std::future::ready(Ok(list)))
    }
}

#[derive(Default)]
pub struct FakeTodos {
    items: Mutex<Vec<Value>>,
}

impl Todos for FakeTodos {
    fn list(&self, _caller: Caller, req: todos::List) -> BoxFuture<'_, Result<Value, Failure>> {
        let items = self.items.lock().unwrap_or_else(PoisonError::into_inner).clone();
        Box::pin(std::future::ready(Ok(json!({
            "date": req.date.unwrap_or_else(|| "2027-01-15".into()),
            "todos": items,
            "scheduled": [],
            "active": null,
        }))))
    }

    fn get(&self, _caller: Caller, req: todos::Id) -> BoxFuture<'_, Result<Value, Failure>> {
        let found = self
            .items
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|item| item["id"] == req.id)
            .cloned();
        Box::pin(std::future::ready(
            found.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "Todo not found.")),
        ))
    }

    fn days(&self, _caller: Caller, req: todos::Range) -> BoxFuture<'_, Result<Value, Failure>> {
        Box::pin(std::future::ready(Ok(json!([{
            "date": req.from,
            "total": 1,
            "completed": 0,
            "archived": false
        }]))))
    }

    fn add(&self, _caller: Caller, req: todos::Add) -> BoxFuture<'_, Result<Value, Failure>> {
        if req.title.trim().is_empty() {
            return Box::pin(std::future::ready(Err(Failure::new(
                Failure::BAD_PARAMS,
                "Title cannot be empty.",
            ))));
        }
        let mut items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        let id = format!("todo-{}", items.len() + 1);
        let item = json!({
            "id": id,
            "title": req.title,
            "completed": false,
            "date": req.date.unwrap_or_else(|| "2027-01-15".into()),
            "source": req.source,
            "externalId": req.external_id,
        });
        items.push(item.clone());
        Box::pin(std::future::ready(Ok(item)))
    }

    fn update(&self, _caller: Caller, req: todos::Update) -> BoxFuture<'_, Result<Value, Failure>> {
        let mut items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(item) = items.iter_mut().find(|item| item["id"] == req.id) else {
            return Box::pin(std::future::ready(Err(Failure::new(
                Failure::NOT_FOUND,
                "Todo not found.",
            ))));
        };
        if let Some(title) = req.title {
            item["title"] = json!(title);
        }
        if let Some(done) = req.completed {
            item["completed"] = json!(done);
        }
        let out = item.clone();
        Box::pin(std::future::ready(Ok(out)))
    }

    fn remove(&self, _caller: Caller, req: todos::Id) -> BoxFuture<'_, Result<(), Failure>> {
        let mut items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        let before = items.len();
        items.retain(|item| item["id"] != req.id);
        if items.len() == before {
            return Box::pin(std::future::ready(Err(Failure::new(
                Failure::NOT_FOUND,
                "Todo not found.",
            ))));
        }
        Box::pin(std::future::ready(Ok(())))
    }
}

#[derive(Default)]
pub struct FakeHarness {
    latest: Mutex<Vec<Session>>,
}

impl Harness for FakeHarness {
    fn put(&self, _caller: Caller, request: fuyu_contracts_agents::harness::Put) -> BoxFuture<'_, Result<(), Failure>> {
        let sessions = request.sessions;
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner) = sessions;
        Box::pin(std::future::ready(Ok(())))
    }
}

#[derive(Default)]
pub struct RenewingHttp {
    pub inner: FakeHttpServer,
    pub mounts: AtomicUsize,
    pub unmounts: AtomicUsize,
    pub same_token: std::sync::atomic::AtomicBool,
    pub unmount_fails: std::sync::atomic::AtomicBool,
}

impl RenewingHttp {
    pub fn token(mount: usize) -> String {
        format!("{mount:064x}")
    }
}

impl HttpServer for RenewingHttp {
    fn listen(&self, caller: Caller, request: Listen) -> BoxFuture<'_, Result<Listening, Failure>> {
        self.inner.listen(caller, request)
    }
    fn mount(&self, caller: Caller, request: Mount) -> BoxFuture<'_, Result<Mounted, Failure>> {
        let mut count = self.mounts.fetch_add(1, Ordering::SeqCst) + 1;
        if self.same_token.load(Ordering::SeqCst) {
            count = 1;
        }
        let token = Self::token(count);
        let mounted = self.inner.mount(caller, request);
        Box::pin(async move { mounted.await.map(|mounted| mounted.with_token(token)) })
    }
    fn unmount(&self, caller: Caller, request: Unmount) -> BoxFuture<'_, Result<(), Failure>> {
        self.unmounts.fetch_add(1, Ordering::SeqCst);
        if self.unmount_fails.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("failed", "still in use")) });
        }
        self.inner.unmount(caller, request)
    }
    fn close(&self, caller: Caller, request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.close(caller, request)
    }
    fn respond(&self, caller: Caller, request: Respond) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.respond(caller, request)
    }
    fn pending(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<Vec<Request>, Failure>> {
        self.inner.pending(caller, request)
    }
}

pub struct EnvHarness {
    pub fs: Arc<FaultyFs>,
    pub http: Arc<FakeHttpServer>,
    pub timer: Arc<FakeTimer>,
    pub clipboard: Arc<FakeClipboard>,
    pub shell: Arc<FakeShellIntegration>,
    pub relay: Arc<FakeRelay>,
    pub legacy: Arc<FakeLegacy>,
    pub island: Arc<FakeIsland>,
    pub commands: Arc<FakeCommands>,
    pub todos: Arc<FakeTodos>,
    pub notes: Arc<FakeNotes>,
    pub history: Arc<FakeHistory>,
    pub harness: Arc<FakeHarness>,
    next_req_id: u64,
}

impl EnvHarness {
    pub fn new() -> Self {
        let fs = Arc::new(FaultyFs::default());
        fs.inner.set_known(KnownDirs::new()
            .with_home(Some("C:/Users/me".into()))
            .with_config(Some("C:/Users/me/AppData/Roaming".into()))
            .with_data(Some("C:/Users/me/.fuyu/engine/data/@fuyu/local-api".into())));
        let notes = Arc::new(FakeNotes::default());
        notes.set_today("2027-01-15");
        Self {
            fs,
            http: Arc::new(FakeHttpServer::default()),
            timer: Arc::new(FakeTimer::default()),
            clipboard: Arc::new(FakeClipboard::default()),
            shell: Arc::new(FakeShellIntegration::default()),
            relay: Arc::new(FakeRelay::default()),
            legacy: Arc::new(FakeLegacy::default()),
            island: Arc::new(FakeIsland::default()),
            commands: Arc::new(FakeCommands::with_all_on()),
            todos: Arc::new(FakeTodos::default()),
            notes,
            history: Arc::new(FakeHistory::default()),
            harness: Arc::new(FakeHarness::default()),
            next_req_id: 0,
        }
    }

    pub fn build(&self, locale: &str) -> Fake<LocalApi> {
        let fs_api: Arc<dyn Fs> = self.fs.clone();
        let timer_api: Arc<dyn Timer> = self.timer.clone();
        let commands_api: Arc<dyn Commands> = self.commands.clone();
        let todos_api: Arc<dyn Todos> = self.todos.clone();
        let harness_api: Arc<dyn Harness> = self.harness.clone();
        Fake::<LocalApi>::new()
            .manifest(CARGO_TOML)
            .at(T0)
            .locale(locale)
            .serve::<FsV1>(fs_api)
            .serve::<HttpServerV1>(self.http.clone())
            .serve::<TimerV1>(timer_api)
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<RelayV1>(self.relay.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<CommandsV1>(commands_api)
            .serve::<TodosV1>(todos_api)
            .serve::<NotesV1>(self.notes.clone())
            .serve::<fuyu_contracts_clipboard::HistoryV1>(self.history.clone())
            .serve::<HarnessV1>(harness_api)
    }

    pub fn saved_config(&self) -> LocalApiConfig {
        let bytes = self
            .fs
            .inner
            .file("C:/Users/me/.fuyu/local-api.json")
            .expect("local-api.json written");
        serde_json::from_slice(&bytes).expect("valid config json")
    }

    pub fn make_request(&mut self, method: &str, path: &str, query: &str, body: &str, token: &str) -> Request {
        self.next_req_id += 1;
        Request::new()
            .with_id(self.next_req_id)
            .with_port(39_271)
            .with_mount("/v1".into())
            .with_method(method.into())
            .with_path(path.into())
            .with_query(query.into())
            .with_headers(vec![
                ("host".into(), "127.0.0.1:39271".into()),
                ("authorization".into(), format!("Bearer {token}")),
            ])
            .with_body((!body.is_empty()).then(|| Content::Text(body.into())))
            .with_arrived_ms(T0)
            .with_deadline_ms(T0 + 60_000)
    }

    pub fn send_sync(
        &mut self,
        fake: &mut Fake<LocalApi>,
        method: &str,
        path: &str,
        query: &str,
        body: &str,
        token: &str,
    ) -> (u16, Value) {
        let req = self.make_request(method, path, query, body, token);
        let id = req.id;
        self.http.wait_for_answer(req.clone());
        fake.emit(HttpServerV1::request(), &req);
        self.answer_for(id).expect("expected immediate HTTP response")
    }

    pub fn send_async(
        &mut self,
        fake: &mut Fake<LocalApi>,
        method: &str,
        path: &str,
        query: &str,
        body: &str,
        token: &str,
    ) -> u64 {
        let req = self.make_request(method, path, query, body, token);
        let id = req.id;
        self.http.wait_for_answer(req.clone());
        fake.emit(HttpServerV1::request(), &req);
        id
    }

    pub fn answer_for(&self, id: u64) -> Option<(u16, Value)> {
        self.http
            .answered()
            .into_iter()
            .find(|ans| ans.id == id)
            .map(|ans| parse_response(&ans.response))
    }
}

fn parse_response(resp: &Response) -> (u16, Value) {
    let text = match resp.body.as_ref() {
        Some(Content::Text(txt)) => txt.as_str(),
        _ => "{}",
    };
    (resp.status, serde_json::from_str(text).expect("response json"))
}
