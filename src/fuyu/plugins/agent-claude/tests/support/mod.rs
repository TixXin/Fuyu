#![allow(dead_code)]

use std::sync::Arc;

use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::approvals::{Approval, Decide, Verdict};
use fuyu_contracts_agents::harness::{About, Answered, Approvals, HarnessV1, Hooks, Put, Rules, Setup, Wish};
use agent_claude::Claude;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Reply, Shown, Told};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const SETTINGS: &str = "C:/home/.claude/settings.json";

pub struct World {
    pub fake: Fake<Claude>,
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
}

impl World {
    pub fn new(settings: Option<&str>) -> Self {
        let relay = Arc::new(FakeRelay::default());
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs::new().with_home(Some("C:\\home".to_owned())));
        if let Some(settings) = settings {
            fs.put(SETTINGS, settings);
        }
        Self::on(relay, fs)
    }

    pub fn on(relay: Arc<FakeRelay>, fs: Arc<FakeFs>) -> Self {
        fs.set_known(KnownDirs::new().with_home(Some("C:\\home".to_owned())));
        let fake = Fake::new()
            .manifest(CARGO)
            .serve::<RelayV1>(relay.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .serve::<FsV1>(fs.clone())
            .start();
        let mut world = Self { fake, relay, fs };
        world.rules(true);
        world
    }

    pub fn told(&mut self, body: Value) {
        let told = Told::new()
            .with_channel("status".to_owned())
            .with_args(vec!["claudeCode".to_owned()])
            .with_body(body.to_string())
            .with_arrived_ms(1);
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn ask(&mut self, id: &str, channel: &str, body: Value) {
        let asked = Asked::new()
            .with_id(id.to_owned())
            .with_channel(channel.to_owned())
            .with_args(vec!["claudeCode".to_owned()])
            .with_body(body.to_string())
            .with_digest(format!("digest-{id}"));
        assert_eq!(self.fake.emit(RelayV1::asked(), &asked), 1);
    }

    pub fn says(&mut self, event: &str, extra: Value) {
        let mut body = json!({ "session_id": "s", "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        self.told(body);
    }

    pub fn file(&self) -> String {
        String::from_utf8(self.fs.file(SETTINGS).expect("settings")).expect("utf-8")
    }

    pub fn settings(&self) -> Value {
        serde_json::from_slice(&self.fs.file(SETTINGS).expect("settings")).expect("json")
    }

    pub fn answer(&self) -> Value {
        let answered = self.relay.answered();
        let Some(Reply::Answer(text)) = answered.last().map(|answer| &answer.reply) else { panic!("{answered:?}") };
        serde_json::from_str(text).expect("json")
    }
}

pub fn tool(session: &str, event: &str, name: &str, input: Value) -> Value {
    json!({ "session_id": session, "hook_event_name": event, "cwd": "C:/work/app", "tool_name": name, "tool_input": input })
}

pub fn commands(entries: &Value) -> Vec<String> {
    entries
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|entry| entry["hooks"].as_array().into_iter().flatten())
        .filter_map(|hook| hook["command"].as_str().map(str::to_owned))
        .collect()
}

impl World {
    fn handed<T: serde::de::DeserializeOwned>(&self, method: &str) -> Vec<T> {
        let calls = self.fake.calls().iter().filter(|call| call.service == "agents.harness/v1" && call.method == method);
        calls.map(|call| serde_json::from_value(call.body.clone()).expect("body")).collect()
    }

    pub fn about(&self) -> About {
        self.handed("describe").pop().expect("described")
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
        self.handed::<Put>("put").pop().map(|put| put.sessions).unwrap_or_default()
    }

    pub fn session(&self, id: &str) -> Session {
        self.sessions().into_iter().find(|one| one.id == id).expect("session")
    }

    pub fn cards(&self) -> Vec<Approval> {
        self.handed::<Approvals>("approvals").pop().map(|list| list.approvals).unwrap_or_default()
    }

    pub fn answers(&self) -> Vec<(String, Option<String>)> {
        self.handed::<Answered>("answered").into_iter().map(|one| (one.id, one.failure)).collect()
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
        if !matches!(verdict, Verdict::Deny | Verdict::HandBack) {
            let card = self.cards().into_iter().find(|card| card.id == id).expect("card");
            self.relay.press(Shown::new(card.id, card.digest));
        }
        self.decide_with(id, verdict, |_| {});
    }
}
