#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use agent_antigravity::Antigravity;
use fuyu_contracts_agents::{
    Session,
    agents::{Agents, AgentsV1, Key},
    harness::{Answered, Harness, HarnessV1},
    jump::{FakeTerminals, Landed, TerminalsV1},
};
use fuyu_contracts_ai::{ai::AiV1, fake::FakeAi};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::{
    Failure, Surface,
    api::{BoxFuture, Caller, Point},
    fake::Fake,
    view::Banner,
};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Told};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const NOW: u64 = 1_800_000_000_000;
pub const HOME: &str = "C:/home";
pub const GEMINI: &str = "C:/home/.gemini";
pub const PROGRAM: &str = "C:/Fuyu/bin/fuyu.exe";

#[derive(Default)]
pub struct Others(pub Mutex<Vec<Session>>);

impl Agents for Others {
    fn sessions(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Session>, Failure>> {
        let list = self.0.lock().expect("others").clone();
        Box::pin(async move { Ok(list) })
    }

    fn open(&self, _: Caller, _: Key) -> BoxFuture<'_, Result<Landed, Failure>> {
        Box::pin(async { Ok(Landed::default()) })
    }
}

#[derive(Default)]
pub struct RecordedHarness {
    pub puts: Mutex<Vec<Vec<Session>>>,
    pub seen: Mutex<Vec<Key>>,
}

impl RecordedHarness {
    pub fn latest(&self) -> Vec<Session> {
        self.puts.lock().expect("puts").last().cloned().unwrap_or_default()
    }

    pub fn seen_ids(&self) -> Vec<String> {
        self.seen
            .lock()
            .expect("seen")
            .iter()
            .map(|k| k.id.clone())
            .collect()
    }
}

impl Harness for RecordedHarness {
    fn put(&self, _: Caller, request: fuyu_contracts_agents::harness::Put) -> BoxFuture<'_, Result<(), Failure>> {
        let sessions = request.sessions;
        self.puts.lock().expect("puts").push(sessions);
        Box::pin(async { Ok(()) })
    }

    fn seen(&self, _: Caller, request: fuyu_contracts_agents::harness::Seen) -> BoxFuture<'_, Result<(), Failure>> {
        let keys = request.keys;
        self.seen.lock().expect("seen").extend(keys);
        Box::pin(async { Ok(()) })
    }

    fn approvals(&self, _: Caller, _: fuyu_contracts_agents::harness::Approvals) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }

    fn answered(&self, _: Caller, _: Answered) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }
}

pub struct World {
    pub fake: Fake<Antigravity>,
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
    pub timer: Arc<FakeTimer>,
    pub terminals: Arc<FakeTerminals>,
    pub ai: Arc<FakeAi>,
    pub legacy: Arc<FakeLegacy>,
    pub island: Arc<FakeIsland>,
    pub others: Arc<Others>,
    pub harness: Arc<RecordedHarness>,
}

pub struct Builder {
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
    pub timer: Arc<FakeTimer>,
    pub terminals: Arc<FakeTerminals>,
    pub ai: Arc<FakeAi>,
    pub legacy: Arc<FakeLegacy>,
    pub island: Arc<FakeIsland>,
    pub others: Arc<Others>,
    pub harness: Arc<RecordedHarness>,
    pub locale: String,
    pub system: String,
    pub settings: BTreeMap<String, Value>,
    pub state: Option<Value>,
    pub at_ms: u64,
}

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    pub fn new() -> Self {
        let relay = Arc::new(FakeRelay::default());
        relay.set_program(PROGRAM);
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs::new().with_home(Some(HOME.to_owned())));
        Self {
            relay,
            fs,
            timer: Arc::new(FakeTimer::default()),
            terminals: Arc::new(FakeTerminals::default()),
            ai: Arc::new(FakeAi::default()),
            legacy: Arc::new(FakeLegacy::default()),
            island: Arc::new(FakeIsland::default()),
            others: Arc::new(Others::default()),
            harness: Arc::new(RecordedHarness::default()),
            locale: "zh-CN".to_owned(),
            system: "windows".to_owned(),
            settings: BTreeMap::new(),
            state: None,
            at_ms: NOW,
        }
    }

    pub fn with_gemini_dir(self) -> Self {
        self.fs.put(&format!("{GEMINI}/.keep"), "");
        self
    }

    pub fn locale(mut self, locale: &str) -> Self {
        self.locale = locale.to_owned();
        self
    }

    pub fn system(mut self, system: &str) -> Self {
        self.system = system.to_owned();
        self
    }

    pub fn setting(mut self, key: &str, val: impl Into<Value>) -> Self {
        self.settings.insert(key.to_owned(), val.into());
        self
    }

    pub fn state(mut self, state: Value) -> Self {
        self.state = Some(state);
        self
    }

    pub fn start(self) -> World {
        let mut fake = Fake::<Antigravity>::new()
            .manifest(CARGO)
            .at(self.at_ms)
            .locale(&self.locale)
            .system(&self.system)
            .serve::<RelayV1>(self.relay.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<TerminalsV1>(self.terminals.clone())
            .serve::<AiV1>(self.ai.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<AgentsV1>(self.others.clone())
            .serve::<HarnessV1>(self.harness.clone());
        for (k, v) in self.settings {
            fake = fake.setting(&k, v);
        }
        if let Some(st) = self.state {
            fake = fake.state(st);
        }
        World {
            fake: fake.start(),
            relay: self.relay,
            fs: self.fs,
            timer: self.timer,
            terminals: self.terminals,
            ai: self.ai,
            legacy: self.legacy,
            island: self.island,
            others: self.others,
            harness: self.harness,
        }
    }
}

impl World {
    pub fn new() -> Self {
        Builder::new().with_gemini_dir().start()
    }

    pub fn strict() -> Self {
        Builder::new().with_gemini_dir().setting("mode", "strict").start()
    }

    pub fn triage() -> Self {
        Builder::new().with_gemini_dir().setting("mode", "triage").start()
    }

    pub fn page(&self) -> Surface {
        Surface::page("sessions")
    }

    pub fn click(&mut self, label: &str) {
        let page = self.page();
        self.fake.click(&page, label);
    }

    pub fn press_banner(&mut self, slot: &str, label: &str) {
        self.fake.click(&Surface::new(Point::Banner, slot), label);
    }

    pub fn banner(&self, slot: &str) -> Option<Banner> {
        self.fake.banner(slot)
    }

    pub fn active_banner(&self) -> Option<(&'static str, Banner)> {
        self.fake
            .banner("approval")
            .map(|b| ("approval", b))
            .or_else(|| self.fake.banner("approval-next").map(|b| ("approval-next", b)))
    }

    pub fn texts(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.texts(&page)
    }

    pub fn shows(&mut self, needle: &str) -> bool {
        self.texts().iter().any(|t| t.contains(needle))
    }

    pub fn rows(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.row_texts(&page, "sessions", 0, 50)
    }

    pub fn set_setting(&mut self, key: &str, val: impl Into<Value>) {
        let mut map = BTreeMap::new();
        map.insert(key.to_owned(), val.into());
        self.fake.change_settings(map);
    }

    pub fn told_status(&mut self, phase: &str, body: Value) {
        let now = self.fake.now();
        let told = Told::new()
            .with_channel("status".to_owned())
            .with_args(vec!["antigravity".to_owned(), phase.to_owned()])
            .with_body(body.to_string())
            .with_arrived_ms(now);
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn told_statusline(&mut self, body: Value) {
        let now = self.fake.now();
        let told = Told::new()
            .with_channel("statusline".to_owned())
            .with_args(vec!["antigravity".to_owned()])
            .with_body(body.to_string())
            .with_arrived_ms(now);
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn ask_cmd(&mut self, id: &str, session: &str, command: &str) {
        let body = json!({
            "conversationId": session,
            "hookEventName": "PreToolUse",
            "workspacePaths": ["file:///C:/work/app"],
            "toolCall": {
                "name": "run_command",
                "args": {
                    "CommandLine": command,
                    "Cwd": "C:/work/app"
                }
            }
        });
        self.ask_raw(id, "approval", body);
    }

    pub fn ask_raw(&mut self, id: &str, channel: &str, body: Value) {
        let now = self.fake.now();
        let asked = Asked::new()
            .with_id(id.to_owned())
            .with_channel(channel.to_owned())
            .with_args(vec!["antigravity".to_owned()])
            .with_body(body.to_string())
            .with_digest(format!("digest-{id}"))
            .with_arrived_ms(now);
        assert_eq!(self.fake.emit(RelayV1::asked(), &asked), 1);
    }

    pub fn read_file(&self, path: &str) -> Option<String> {
        self.fs
            .file(path)
            .map(|bytes| String::from_utf8(bytes).expect("utf-8"))
    }
}
