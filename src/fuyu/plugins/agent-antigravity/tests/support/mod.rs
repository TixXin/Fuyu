#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use agent_antigravity::Antigravity;
use fuyu_contracts_agents::{
    Session,
    approvals::{Approval, Decide, Verdict},
    harness::{About, Answered, Approvals, Harness, HarnessV1, Hooks, Put, Rules, Seen, Setup, Wish},
};
use fuyu_contracts_ai::{ai::AiV1, fake::FakeAi};
use fuyu_plugin::{
    Failure, Surface,
    api::{BoxFuture, Caller, Point},
    fake::Fake,
};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Shown, Told};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const NOW: u64 = 1_800_000_000_000;
pub const HOME: &str = "C:/home";
pub const GEMINI: &str = "C:/home/.gemini";
pub const PROGRAM: &str = "C:/Fuyu/bin/fuyu.exe";

#[derive(Default)]
pub struct RecordedHarness {
    pub puts: Mutex<Vec<Vec<Session>>>,
    pub cards: Mutex<Vec<Approval>>,
    pub about: Mutex<Option<About>>,
    pub answered: Mutex<Vec<(String, Option<String>)>>,
}

impl Harness for RecordedHarness {
    fn put(&self, _: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.puts.lock().expect("puts").push(request.sessions);
        Box::pin(async { Ok(()) })
    }

    fn seen(&self, _: Caller, _: Seen) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }

    fn approvals(&self, _: Caller, request: Approvals) -> BoxFuture<'_, Result<(), Failure>> {
        *self.cards.lock().expect("cards") = request.approvals;
        Box::pin(async { Ok(()) })
    }

    fn answered(&self, _: Caller, answered: Answered) -> BoxFuture<'_, Result<(), Failure>> {
        self.answered.lock().expect("answered").push((answered.id, answered.failure));
        Box::pin(async { Ok(()) })
    }

    fn describe(&self, _: Caller, about: About) -> BoxFuture<'_, Result<(), Failure>> {
        *self.about.lock().expect("about") = Some(about);
        Box::pin(async { Ok(()) })
    }
}

pub struct World {
    pub fake: Fake<Antigravity>,
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
    pub timer: Arc<FakeTimer>,
    pub ai: Arc<FakeAi>,
    pub legacy: Arc<FakeLegacy>,
    pub harness: Arc<RecordedHarness>,
}

pub struct Builder {
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
    pub timer: Arc<FakeTimer>,
    pub ai: Arc<FakeAi>,
    pub legacy: Arc<FakeLegacy>,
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
            ai: Arc::new(FakeAi::default()),
            legacy: Arc::new(FakeLegacy::default()),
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
            .serve::<AiV1>(self.ai.clone())
            .serve::<LegacyV1>(self.legacy.clone())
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
            ai: self.ai,
            legacy: self.legacy,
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
        Surface::new(Point::Settings, "recent")
    }

    pub fn texts(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.texts(&page)
    }

    pub fn shows(&mut self, needle: &str) -> bool {
        self.texts().iter().any(|t| t.contains(needle))
    }

    pub fn about(&self) -> About {
        self.harness.about.lock().expect("about").clone().expect("described")
    }

    pub fn hooks(&self) -> Hooks {
        self.about().hooks
    }

    pub fn note(&self) -> String {
        self.about().note
    }

    pub fn trouble(&self) -> String {
        self.about().trouble
    }

    pub fn sessions(&self) -> Vec<Session> {
        self.harness.puts.lock().expect("puts").last().cloned().unwrap_or_default()
    }

    pub fn session(&self, id: &str) -> Session {
        self.sessions().into_iter().find(|one| one.id == id).expect("session")
    }

    pub fn cards(&self) -> Vec<Approval> {
        self.harness.cards.lock().expect("cards").clone()
    }

    pub fn answers(&self) -> Vec<(String, Option<String>)> {
        self.harness.answered.lock().expect("answered").clone()
    }

    pub fn setup(&mut self, wish: Wish) {
        assert_eq!(self.fake.emit(HarnessV1::setup(), &Setup::new(String::new(), wish)), 1);
    }

    pub fn install(&mut self) {
        self.setup(Wish::Install);
    }

    pub fn uninstall(&mut self) {
        self.setup(Wish::Uninstall);
    }

    pub fn check(&mut self) {
        self.setup(Wish::Check);
    }

    pub fn rules(&mut self, approve: bool) {
        assert_eq!(self.fake.emit(HarnessV1::rules(), &Rules::new(approve)), 1);
    }

    pub fn decide_with(&mut self, id: &str, verdict: Verdict, change: impl FnOnce(&mut Decide)) {
        let card = self.cards().into_iter().find(|card| card.id == id).expect("card");
        let mut decide = Decide::new(card.id, card.digest, verdict);
        change(&mut decide);
        assert_eq!(self.fake.emit(HarnessV1::decide(), &decide), 1);
    }

    pub fn decide(&mut self, id: &str, verdict: Verdict) {
        if verdict == Verdict::Allow {
            let card = self.cards().into_iter().find(|card| card.id == id).expect("card");
            self.relay.press(Shown::new(card.id, card.digest));
        }
        self.decide_with(id, verdict, |_| {});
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
