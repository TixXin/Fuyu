#![allow(dead_code)]

use fuyu_contracts_sync::data::{Entry, NOTES, SyncDataV1, TODOS, UNKNOWN_AT};
use sync::feed::{Got, to_write};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use fuyu_contracts_clipboard::{FakeHistory, HistoryV1, snippets::{FakeSnippets, SnippetsV1}};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_planner::{
    notes::FakeNotes,
    todos::{Add, Day, Id, List, Listing, Range, Todo, Todos, Update},
};
use fuyu_plugin::api::{BoxFuture, Caller, Contract, Inbound, Parts, Wire, raw};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::Failure;
use fuyu_system_base::{Bytes, Content, timer::{FakeTimer, TimerV1}};
use fuyu_system_data::fs::{
    At, Contents, Edit, FakeFs, Fs, FsV1, KnownDirs, Listing as FsListing, Put, Read, Remove,
    Rename, Stat, Status,
};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::{
    power::{FakePower, PowerV1},
    secrets::{FakeSecrets, SecretsV1},
    crypto::{CryptoV1, FakeCrypto},
};
use fuyu_system_net::net::{FakeNet, NetV1};
use serde_json::{Value, json};
use sync::Sync;

pub const MANIFEST: &str = include_str!("../../Cargo.toml");
pub const FIXED_NOW_MS: u64 = 1_800_000_000_000;
pub const TEST_PLUGIN: &str = "test-plugin";

#[derive(Default)]
struct FsFaults {
    unreadable: BTreeSet<String>,
    oversized: BTreeMap<String, u64>,
}

pub struct FaultyFs {
    pub inner: Arc<FakeFs>,
    faults: Mutex<FsFaults>,
}

impl Default for FaultyFs {
    fn default() -> Self {
        Self::new(Arc::new(FakeFs::default()))
    }
}

impl FaultyFs {
    pub fn new(inner: Arc<FakeFs>) -> Self {
        Self {
            inner,
            faults: Mutex::new(FsFaults::default()),
        }
    }

    pub fn set_unreadable(&self, full_or_rel_path: &str, on: bool) {
        let mut guard = self.lock();
        if on {
            guard.unreadable.insert(full_or_rel_path.to_owned());
        } else {
            guard.unreadable.remove(full_or_rel_path);
        }
    }

    pub fn set_oversized(&self, full_or_rel_path: &str, size: Option<u64>) {
        let mut guard = self.lock();
        match size {
            Some(sz) => {
                guard.oversized.insert(full_or_rel_path.to_owned(), sz);
            }
            None => {
                guard.oversized.remove(full_or_rel_path);
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, FsFaults> {
        self.faults.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn matches_fault(&self, caller: &Caller, raw_path: &str) -> (bool, Option<u64>) {
        let clean = raw_path.trim_end_matches('/');
        let full = if clean.starts_with('/') || clean.get(1..3) == Some(":/") {
            clean.to_owned()
        } else {
            format!("data/{}/{clean}", caller.plugin().unwrap_or(""))
        };
        let guard = self.lock();
        let unrd = guard.unreadable.contains(clean) || guard.unreadable.contains(&full);
        let over = guard
            .oversized
            .get(clean)
            .or_else(|| guard.oversized.get(&full))
            .copied();
        (unrd, over)
    }
}

impl Fs for FaultyFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        let (unreadable, oversized) = self.matches_fault(&caller, &request.path);
        if unreadable {
            return Box::pin(std::future::ready(Err(Failure::new(
                "io",
                format!("simulated read error on {}", request.path),
            ))));
        }
        if let Some(size) = oversized {
            return Box::pin(std::future::ready(Ok(Contents {
                content: Content::Bytes(Bytes(vec![b'{'; 32])),
                size,
            })));
        }
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        let (unreadable, _) = self.matches_fault(&caller, &request.path);
        if unreadable {
            return Box::pin(std::future::ready(Err(Failure::new(
                "io",
                "simulated write error",
            ))));
        }
        self.inner.write(caller, request)
    }

    fn edit(&self, caller: Caller, request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.edit(caller, request)
    }

    fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        self.inner.undo(caller, request)
    }

    fn append(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.append(caller, request)
    }

    fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<FsListing, Failure>> {
        let (unreadable, _) = self.matches_fault(&caller, &request.path);
        if unreadable {
            return Box::pin(std::future::ready(Err(Failure::new(
                "io",
                "simulated list error",
            ))));
        }
        self.inner.list(caller, request)
    }

    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        self.inner.stat(caller, request)
    }

    fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.create_dir(caller, request)
    }

    fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.rename(caller, request)
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.remove(caller, request)
    }

    fn trash(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.trash(caller, request)
    }

    fn known_dirs(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        self.inner.known_dirs(caller, request)
    }
}

struct TodosState {
    today: String,
    ready: bool,
    next_id: u64,
    items: Vec<Todo>,
}

pub struct FakeTodos(Mutex<TodosState>);

impl Default for FakeTodos {
    fn default() -> Self {
        Self(Mutex::new(TodosState {
            today: "2027-01-15".into(),
            ready: true,
            next_id: 1,
            items: Vec::new(),
        }))
    }
}

impl FakeTodos {
    pub fn set_ready(&self, ready: bool) {
        self.lock().ready = ready;
    }

    pub fn set_today(&self, date: &str) {
        self.lock().today = date.to_owned();
    }

    pub fn put_local(&self, id: &str, title: &str, completed: bool) {
        let mut st = self.lock();
        let today = st.today.clone();
        st.items.retain(|t| t.id != id);
        st.items.push(Todo {
            id: id.to_owned(),
            title: title.to_owned(),
            completed,
            date: today,
            ..Todo::default()
        });
    }

    pub fn all(&self) -> Vec<Todo> {
        self.lock().items.clone()
    }

    fn lock(&self) -> MutexGuard<'_, TodosState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Todos for FakeTodos {
    fn list(&self, _caller: Caller, request: List) -> BoxFuture<'_, Result<Listing, Failure>> {
        let st = self.lock();
        if !st.ready {
            return Box::pin(std::future::ready(Err(Failure::new(
                Failure::NOT_READY,
                "todos not ready",
            ))));
        }
        let date = request.date.unwrap_or_else(|| st.today.clone());
        let mut todos = Vec::new();
        let mut scheduled = Vec::new();
        for item in &st.items {
            if item.date <= st.today {
                todos.push(item.clone());
            } else {
                scheduled.push(item.clone());
            }
        }
        Box::pin(std::future::ready(Ok(Listing {
            date,
            todos,
            scheduled,
            active: None,
        })))
    }

    fn get(&self, _caller: Caller, request: Id) -> BoxFuture<'_, Result<Todo, Failure>> {
        let st = self.lock();
        let res = st
            .items
            .iter()
            .find(|t| t.id == request.id)
            .cloned()
            .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "not found"));
        Box::pin(std::future::ready(res))
    }

    fn days(&self, _caller: Caller, _request: Range) -> BoxFuture<'_, Result<Vec<Day>, Failure>> {
        Box::pin(std::future::ready(Ok(Vec::new())))
    }

    fn add(&self, _caller: Caller, request: Add) -> BoxFuture<'_, Result<Todo, Failure>> {
        let mut st = self.lock();
        if !st.ready {
            return Box::pin(std::future::ready(Err(Failure::new(
                Failure::NOT_READY,
                "todos not ready",
            ))));
        }
        if let (Some(src), Some(ext)) = (&request.source, &request.external_id)
            && let Some(existing) = st
                .items
                .iter_mut()
                .find(|t| t.source.as_ref() == Some(src) && t.external_id.as_ref() == Some(ext))
        {
            existing.title = request.title;
            existing.project = request.project;
            existing.note = request.note;
            existing.deadline = request.deadline;
            if let Some(d) = request.date {
                existing.date = d;
            }
            existing.time = request.time;
            existing.priority = request.priority;
            let cloned = existing.clone();
            return Box::pin(std::future::ready(Ok(cloned)));
        }
        let id = format!("local-{}", st.next_id);
        st.next_id += 1;
        let date = request.date.unwrap_or_else(|| st.today.clone());
        let item = Todo {
            id,
            title: request.title,
            completed: false,
            date,
            project: request.project,
            priority: request.priority,
            time: request.time,
            deadline: request.deadline,
            note: request.note,
            source: request.source,
            external_id: request.external_id,
            ..Todo::default()
        };
        st.items.push(item.clone());
        Box::pin(std::future::ready(Ok(item)))
    }

    fn update(&self, _caller: Caller, request: Update) -> BoxFuture<'_, Result<Todo, Failure>> {
        let mut st = self.lock();
        let Some(item) = st.items.iter_mut().find(|t| t.id == request.id) else {
            return Box::pin(std::future::ready(Err(Failure::new(
                Failure::NOT_FOUND,
                "not found",
            ))));
        };
        if let Some(t) = request.title {
            item.title = t;
        }
        if let Some(p) = request.project {
            item.project = (!p.is_empty()).then_some(p);
        }
        if let Some(n) = request.note {
            item.note = (!n.is_empty()).then_some(n);
        }
        if let Some(d) = request.deadline {
            item.deadline = (!d.is_empty()).then_some(d);
        }
        if let Some(tm) = request.time {
            item.time = (!tm.is_empty()).then_some(tm);
        }
        if let Some(dt) = request.date {
            item.date = dt;
        }
        if let Some(done) = request.completed {
            item.completed = done;
        }
        let cloned = item.clone();
        Box::pin(std::future::ready(Ok(cloned)))
    }

    fn remove(&self, _caller: Caller, request: Id) -> BoxFuture<'_, Result<(), Failure>> {
        let mut st = self.lock();
        let before = st.items.len();
        st.items.retain(|t| t.id != request.id);
        if st.items.len() == before {
            Box::pin(std::future::ready(Err(Failure::new(
                Failure::NOT_FOUND,
                "not found",
            ))))
        } else {
            Box::pin(std::future::ready(Ok(())))
        }
    }
}

pub struct TestWorld {
    pub raw_fs: Arc<FakeFs>,
    pub fs: Arc<FaultyFs>,
    pub net: Arc<FakeNet>,
    pub secrets: Arc<FakeSecrets>,
    pub timer: Arc<FakeTimer>,
    pub clipboard: Arc<FakeClipboard>,
    pub legacy: Arc<FakeLegacy>,
    pub shell: Arc<FakeShellIntegration>,
    pub island: Arc<FakeIsland>,
    pub todos: Arc<FakeTodos>,
    pub notes: Arc<FakeNotes>,
    pub power: Arc<FakePower>,
    pub snippets: Arc<FakeSnippets>,
    pub history: Arc<FakeHistory>,
    pub crypto: Arc<FakeCrypto>,
}

impl Default for TestWorld {
    fn default() -> Self {
        Self::with_shared_fs(Arc::new(FakeFs::default()))
    }
}

impl TestWorld {
    pub fn with_shared_fs(raw_fs: Arc<FakeFs>) -> Self {
        let notes = Arc::new(FakeNotes::default());
        notes.set_today("2027-01-15");
        Self {
            fs: Arc::new(FaultyFs::new(Arc::clone(&raw_fs))),
            raw_fs,
            net: Arc::new(FakeNet::default()),
            secrets: Arc::new(FakeSecrets::default()),
            timer: Arc::new(FakeTimer::default()),
            clipboard: Arc::new(FakeClipboard::default()),
            legacy: Arc::new(FakeLegacy::default()),
            shell: Arc::new(FakeShellIntegration::default()),
            island: Arc::new(FakeIsland::default()),
            todos: Arc::new(FakeTodos::default()),
            notes,
            power: Arc::new(FakePower::default()),
            snippets: Arc::new(FakeSnippets::default()),
            history: Arc::new(FakeHistory::default()),
            crypto: Arc::new(FakeCrypto::default()),
        }
    }

    pub fn seed_key(&self, key: &[u8]) {
        let name = sync::config::ENCRYPTION_DATA_KEY_SECRET.to_owned();
        self.crypto.all().kept.insert(name, key.to_vec());
    }

    pub fn kept_key(&self) -> Option<Vec<u8>> {
        self.crypto.all().kept.get(sync::config::ENCRYPTION_DATA_KEY_SECRET).cloned()
    }

    pub fn builder(&self, locale: &str) -> Fake<Sync> {
        Fake::<Sync>::new()
            .manifest(MANIFEST)
            .locale(locale)
            .at(FIXED_NOW_MS)
            .serve::<FsV1>(Arc::clone(&self.fs) as Arc<dyn Fs>)
            .serve::<NetV1>(self.net.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<PowerV1>(self.power.clone())
            .serve::<SnippetsV1>(self.snippets.clone())
            .serve::<HistoryV1>(self.history.clone())
            .serve::<CryptoV1>(self.crypto.clone())
    }

    pub fn boot(&self, locale: &str) -> Fake<Sync> {
        self.builder(locale).start()
    }

    pub fn boot_with_state(&self, locale: &str, state: Value) -> Fake<Sync> {
        self.builder(locale).state(state).start()
    }

    pub fn put_own_file(&self, rel: &str, bytes: impl Into<Vec<u8>>) {
        self.raw_fs.put(&format!("data/{TEST_PLUGIN}/{rel}"), bytes);
    }

    pub fn own_file(&self, rel: &str) -> Option<Vec<u8>> {
        self.raw_fs.file(&format!("data/{TEST_PLUGIN}/{rel}"))
    }

    pub fn slim_fs(&self) -> Arc<dyn sync::services::Fs> {
        bridge::<FsV1, sync::services::FsV1>(self.fs.clone() as Arc<dyn Fs>)
    }

    pub fn slim_net(&self) -> Arc<dyn sync::services::Net> {
        bridge::<NetV1, sync::services::NetV1>(self.net.clone())
    }

    pub fn slim_secrets(&self) -> Arc<dyn sync::services::Secrets> {
        bridge::<SecretsV1, sync::services::SecretsV1>(self.secrets.clone())
    }

    pub fn slim_timer(&self) -> Arc<dyn sync::services::Timer> {
        bridge::<TimerV1, sync::services::TimerV1>(self.timer.clone())
    }

    pub fn e2ee_deps(&self) -> sync::e2ee::E2eeDeps {
        sync::e2ee::E2eeDeps {
            fs: self.slim_fs(),
            net: self.slim_net(),
            secrets: self.slim_secrets(),
            timer: self.slim_timer(),
            keys: Arc::new(sync::crypto::Keys::new(self.crypto.clone())),
        }
    }
}

struct PluginWire(Arc<dyn Wire>);

impl Wire for PluginWire {
    fn call<'a>(
        &'a self,
        mut caller: Caller,
        method: &'a str,
        body: Vec<u8>,
        parts: Parts,
    ) -> BoxFuture<'a, Result<Vec<u8>, Failure>> {
        if caller.plugin().is_none() {
            caller = Caller::of(&Arc::from(TEST_PLUGIN));
        }
        self.0.call(caller, method, body, parts)
    }
}

fn bridge<Whole: Contract, Slim: Contract>(api: Arc<Whole::Api>) -> Arc<Slim::Api> {
    Slim::proxy(Arc::new(PluginWire(Whole::serve(api))))
}

pub fn call(fake: &mut Fake<sync::Sync>, method: &str, body: Value) {
    fake.send(Inbound::Call {
        id: 9_000,
        service: SyncDataV1::NAME.to_owned(),
        method: method.to_owned(),
        body: raw(&body).unwrap(),
        caller: vec!["@fuyu/todos".to_owned()],
    });
}

pub fn now_or_never<F: std::future::Future>(future: F) -> F::Output {
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    match Box::pin(future).as_mut().poll(&mut context) {
        std::task::Poll::Ready(output) => output,
        std::task::Poll::Pending => panic!("the fake did not answer at once"),
    }
}

impl TestWorld {
    fn planner_note(&self) -> (String, String) {
        let daily = now_or_never(fuyu_contracts_planner::notes::Notes::get(
            &*self.notes,
            fuyu_plugin::api::Caller::default(),
            fuyu_contracts_planner::notes::Ask { date: None },
        ))
        .unwrap();
        (daily.date, daily.note)
    }

    pub fn round(&self, fake: &mut Fake<sync::Sync>, start: impl FnOnce(&mut Fake<sync::Sync>)) {
        for store in [TODOS, NOTES] {
            call(fake, "offer", json!({ "store": store }));
        }
        start(fake);
        let todos: Vec<Entry> = self
            .todos
            .all()
            .into_iter()
            .map(|todo| Entry {
                id: todo.id,
                at_ms: UNKNOWN_AT,
                deleted: false,
                value: json!({
                    "title": todo.title,
                    "completed": todo.completed,
                    "date": todo.date,
                    "scheduled": false,
                }),
            })
            .collect();
        let (date, text) = self.planner_note();
        let value = if text.is_empty() { json!({}) } else { json!({ "text": text }) };
        let notes = vec![Entry { id: date, at_ms: UNKNOWN_AT, deleted: false, value }];
        let got = Got::from_iter([(TODOS.to_owned(), todos), (NOTES.to_owned(), notes)]);
        for ask in 1..=12 {
            for (store, entries) in &got {
                let page = json!({ "ask": ask, "store": store, "entries": entries });
                call(fake, "give", page);
            }
        }
        for (store, entries) in now_or_never(to_write(self.slim_fs(), got)) {
            for entry in entries {
                if store == NOTES {
                    self.notes.put(&entry.id, entry.value["text"].as_str().unwrap_or_default());
                } else if !entry.deleted {
                    let title = entry.value["title"].as_str().unwrap_or_default();
                    let done = entry.value["completed"].as_bool() == Some(true);
                    self.todos.put_local(&entry.id, title, done);
                }
            }
        }
    }
}
