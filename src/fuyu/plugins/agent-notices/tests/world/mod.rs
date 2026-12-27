use std::sync::{Arc, Mutex, PoisonError};

use agent_notices::AgentNotices;
use fuyu_contracts_agents::{
    Session, Status,
    agents::{Agents, AgentsV1, Key},
    jump::{FakeTerminals, Landed, Reach, TerminalsV1},
};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::Failure;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_desktop::windows::{FakeWindows, WindowsV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_sound::audio::{AudioV1, FakeAudio};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const START_MS: u64 = 1_800_000_000_000;

pub struct FakeAgents {
    pub sessions: Mutex<Vec<Session>>,
    pub opened: Mutex<Vec<Key>>,
    pub fail: Mutex<Option<String>>,
    pub landed: Mutex<Landed>,
}

impl Default for FakeAgents {
    fn default() -> Self {
        Self {
            sessions: Mutex::default(),
            opened: Mutex::default(),
            fail: Mutex::default(),
            landed: Mutex::new(Landed::new()
                .with_reach(Reach::Session)
                .with_app("Windows Terminal".to_owned())
                .with_why(None)
                .with_extension(String::new())),
        }
    }
}

impl FakeAgents {
    pub fn set(&self, list: Vec<Session>) {
        *self.sessions.lock().unwrap_or_else(PoisonError::into_inner) = list;
    }

    pub fn set_error(&self, message: Option<&str>) {
        *self.fail.lock().unwrap_or_else(PoisonError::into_inner) = message.map(str::to_owned);
    }

    pub fn set_landed(&self, landed: Landed) {
        *self.landed.lock().unwrap_or_else(PoisonError::into_inner) = landed;
    }

    pub fn opened(&self) -> Vec<Key> {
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

pub struct World {
    pub agents: Arc<FakeAgents>,
    pub terminals: Arc<FakeTerminals>,
    pub island: Arc<FakeIsland>,
    pub audio: Arc<FakeAudio>,
    pub fs: Arc<FakeFs>,
    pub timer: Arc<FakeTimer>,
    pub windows: Arc<FakeWindows>,
    pub shell: Arc<FakeShellIntegration>,
    pub legacy: Arc<FakeLegacy>,
}

impl World {
    pub fn new() -> Self {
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

    pub fn fake(&self) -> Fake<AgentNotices> {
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

    pub fn push_sessions(&self, fake: &mut Fake<AgentNotices>, list: Vec<Session>) {
        self.agents.set(list.clone());
        fake.emit(AgentsV1::sessions(), &list);
    }
}

pub fn session(id: &str, status: Status, detail: &str, updated_ms: u64) -> Session {
    Session::new(id.to_owned())
        .with_agent("claudeCode".to_owned())
        .with_title(format!("Task {id}"))
        .with_folder("/projects/fuyu".to_owned())
        .with_status(status)
        .with_detail(detail.to_owned())
        .with_started_ms(START_MS - 30_000)
        .with_updated_ms(updated_ms)
        .with_turn_ms(START_MS - 20_000)
        .with_last_prompt("Run checks".to_owned())
        .with_listed(true)
        .with_unseen(true)
}
