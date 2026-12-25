#![allow(dead_code)]

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use agent_history::{AgentHistory, PAGE};
use fuyu_contracts_agents::agents::{Agents, AgentsV1, Key};
use fuyu_contracts_agents::jump::{FakeTerminals, Landed, Reach, TerminalsV1};
use fuyu_contracts_agents::{Session, Status};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Failure, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::fs::{At, Contents, Edit, FakeFs, Fs, FsV1, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, Status as FsStatus};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const NOON: u64 = 1_797_480_000_000;
pub const TODAY: &str = "2026-12-17";
pub const HOUR: u64 = 3_600_000;
pub const DAY: u64 = 24 * HOUR;

pub fn page() -> Surface {
    Surface::page(PAGE)
}

pub fn session(id: &str, updated_ms: u64) -> Session {
    Session {
        id: id.to_owned(),
        title: format!("Title {id}"),
        folder: "/work/app".to_owned(),
        status: Status::Done,
        updated_ms,
        agent: "claudeCode".to_owned(),
        listed: true,
        ..Session::default()
    }
}

pub fn due(id: &str) -> Due {
    Due {
        id: id.to_owned(),
        seq: 1,
        due_ms: 0,
        fired_ms: 0,
        missed: false,
    }
}

pub fn sync_now(fake: &mut Fake<AgentHistory>) {
    fake.emit(TimerV1::due(), &due("sync"));
}

pub fn retry_now(fake: &mut Fake<AgentHistory>) {
    fake.emit(TimerV1::due(), &due("retry"));
}

pub fn midnight_now(fake: &mut Fake<AgentHistory>) {
    fake.emit(TimerV1::due(), &due("midnight"));
}

#[derive(Default)]
struct AgentsState {
    sessions: Vec<Session>,
    opened: Vec<Key>,
    open_result: Option<Result<Landed, Failure>>,
    sessions_error: Option<Failure>,
}

#[derive(Default)]
pub struct FakeAgents {
    state: Mutex<AgentsState>,
}

impl FakeAgents {
    pub fn set_sessions(&self, sessions: Vec<Session>) {
        self.lock().sessions = sessions;
    }

    pub fn set_sessions_error(&self, error: Option<Failure>) {
        self.lock().sessions_error = error;
    }

    pub fn set_open(&self, result: Result<Landed, Failure>) {
        self.lock().open_result = Some(result);
    }

    pub fn opened(&self) -> Vec<Key> {
        self.lock().opened.clone()
    }

    fn lock(&self) -> MutexGuard<'_, AgentsState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Agents for FakeAgents {
    fn sessions(&self, _caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Session>, Failure>> {
        let state = self.lock();
        let answer = match &state.sessions_error {
            Some(error) => Err(error.clone()),
            None => Ok(state.sessions.clone()),
        };
        Box::pin(std::future::ready(answer))
    }

    fn open(&self, _caller: Caller, key: Key) -> BoxFuture<'_, Result<Landed, Failure>> {
        let mut state = self.lock();
        state.opened.push(key);
        let answer = state.open_result.clone().unwrap_or_else(|| {
            Ok(Landed {
                reach: Reach::Session,
                ..Landed::default()
            })
        });
        Box::pin(std::future::ready(answer))
    }
}

#[derive(Default)]
struct Faults {
    fail_list: Option<Failure>,
    fail_read_suffix: BTreeSet<String>,
    fail_rename_suffix: BTreeSet<String>,
    fail_write_suffix: BTreeSet<String>,
}

#[derive(Default)]
pub struct FaultyFs {
    inner: FakeFs,
    faults: Mutex<Faults>,
}

impl FaultyFs {
    pub fn put_own(&self, rel: &str, content: &str) {
        self.inner.put(&format!("data/test-plugin/{rel}"), content.as_bytes().to_vec());
    }

    pub fn put_abs(&self, abs: &str, content: &str) {
        self.inner.put(abs, content.as_bytes().to_vec());
    }

    pub fn own_text(&self, rel: &str) -> Option<String> {
        self.inner
            .file(&format!("data/test-plugin/{rel}"))
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }

    pub fn fail_list(&self, error: Option<Failure>) {
        self.lock().fail_list = error;
    }

    pub fn hold_read(&self, suffix: &str) {
        self.lock().fail_read_suffix.insert(suffix.to_owned());
    }

    pub fn release_read(&self, suffix: &str) {
        self.lock().fail_read_suffix.remove(suffix);
    }

    pub fn hold_rename(&self, suffix: &str) {
        self.lock().fail_rename_suffix.insert(suffix.to_owned());
    }

    pub fn release_rename(&self, suffix: &str) {
        self.lock().fail_rename_suffix.remove(suffix);
    }

    fn lock(&self) -> MutexGuard<'_, Faults> {
        self.faults.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Fs for FaultyFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        if self.lock().fail_read_suffix.iter().any(|s| request.path.ends_with(s)) {
            return Box::pin(std::future::ready(Err(Failure::new("io", "temporarily unreadable"))));
        }
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        if self.lock().fail_write_suffix.iter().any(|s| request.path.ends_with(s)) {
            return Box::pin(std::future::ready(Err(Failure::new("io", "disk full"))));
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

    fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        if let Some(err) = self.lock().fail_list.clone() {
            return Box::pin(std::future::ready(Err(err)));
        }
        self.inner.list(caller, request)
    }

    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<FsStatus>, Failure>> {
        self.inner.stat(caller, request)
    }

    fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.create_dir(caller, request)
    }

    fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        if self.lock().fail_rename_suffix.iter().any(|s| request.to.ends_with(s)) {
            return Box::pin(std::future::ready(Err(Failure::new("io", "disk full"))));
        }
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

pub struct World {
    pub agents: Arc<FakeAgents>,
    pub terminals: Arc<FakeTerminals>,
    pub fs: Arc<FaultyFs>,
    pub timer: Arc<FakeTimer>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        Self {
            agents: Arc::default(),
            terminals: Arc::default(),
            fs: Arc::default(),
            timer: Arc::default(),
            island: Arc::default(),
            legacy: Arc::default(),
        }
    }

    pub fn fake(&self) -> Fake<AgentHistory> {
        Fake::<AgentHistory>::new()
            .manifest(CARGO)
            .at(NOON)
            .utc_offset(480)
            .serve::<AgentsV1>(self.agents.clone())
            .serve::<TerminalsV1>(self.terminals.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }
}
