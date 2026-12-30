#![allow(dead_code)]

use std::sync::Arc;

use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::approvals::{Approval, Decide, Verdict};
use fuyu_contracts_agents::harness::{About, Answered, Approvals, HarnessV1, Hooks, Put, Rules, Setup, Wish};
use agent_codex::Codex;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Shown, Told};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const CONFIG: &str = "C:/home/.codex/config.toml";
pub const BEGIN: &str = "# BEGIN fuyu next hooks";
pub const END: &str = "# END fuyu next hooks";
pub const STATUS: &str = "'C:/fuyu-home/bin/fuyu.exe' relay status codex";
pub const APPROVAL: &str = "'C:/fuyu-home/bin/fuyu.exe' relay approval codex";

pub struct World {
    pub fake: Fake<Codex>,
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
}

pub fn fakes(config: Option<&str>) -> (Arc<FakeRelay>, Arc<FakeFs>) {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs::new().with_home(Some("C:\\home".to_owned())));
    if let Some(config) = config {
        fs.put(CONFIG, config);
    }
    (relay, fs)
}

impl World {
    pub fn new(config: Option<&str>) -> Self {
        let (relay, fs) = fakes(config);
        Self::on(relay, fs, None)
    }

    pub fn on(relay: Arc<FakeRelay>, fs: Arc<FakeFs>, state: Option<Value>) -> Self {
        let mut fake = Fake::new().manifest(CARGO);
        if let Some(state) = state {
            fake = fake.state(state);
        }
        let fake = fake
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
            .with_args(vec!["codex".to_owned()])
            .with_body(body.to_string())
            .with_arrived_ms(1);
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn says(&mut self, event: &str, extra: Value) {
        let mut body = json!({ "session_id": "s", "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        self.told(body);
    }

    pub fn ask(&mut self, id: &str, body: Value) {
        let asked = Asked::new()
            .with_id(id.to_owned())
            .with_channel("approval".to_owned())
            .with_args(vec!["codex".to_owned()])
            .with_body(body.to_string())
            .with_digest(format!("digest-{id}"));
        assert_eq!(self.fake.emit(RelayV1::asked(), &asked), 1);
    }

    pub fn file(&self) -> String {
        String::from_utf8(self.fs.file(CONFIG).expect("config")).expect("utf-8")
    }

    pub fn config(&self) -> toml::Table {
        toml::from_str(self.file().trim_start_matches('\u{feff}')).expect("toml")
    }

    pub fn commands(&self, event: &str) -> Vec<String> {
        let config = self.config();
        let Some(groups) = config.get("hooks").and_then(|hooks| hooks.get(event)).and_then(toml::Value::as_array) else {
            return Vec::new();
        };
        groups
            .iter()
            .flat_map(|group| group.get("hooks").and_then(toml::Value::as_array).into_iter().flatten())
            .filter_map(|hook| hook.get("command").and_then(toml::Value::as_str).map(str::to_owned))
            .collect()
    }
}

pub fn request(tool: &str, input: Value) -> Value {
    json!({ "session_id": "s", "hook_event_name": "PermissionRequest", "cwd": "C:/work/app", "tool_name": tool, "tool_input": input })
}

impl World {
    fn handed(&self, method: &str) -> Option<Value> {
        let mut calls = self.fake.calls().iter().filter(|call| call.service == "agents.harness/v1" && call.method == method);
        calls.next_back().map(|call| call.body.clone())
    }

    pub fn about(&self) -> About {
        serde_json::from_value(self.handed("describe").expect("described")).expect("about")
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
        let put = self.handed("put").map(|body| serde_json::from_value::<Put>(body).expect("put"));
        put.map(|put| put.sessions).unwrap_or_default()
    }

    pub fn session(&self, id: &str) -> Session {
        self.sessions().into_iter().find(|one| one.id == id).expect("session")
    }

    pub fn cards(&self) -> Vec<Approval> {
        let list = self.handed("approvals").map(|body| serde_json::from_value::<Approvals>(body).expect("approvals"));
        list.map(|list| list.approvals).unwrap_or_default()
    }

    pub fn answers(&self) -> Vec<(String, Option<String>)> {
        let calls = self.fake.calls().iter().filter(|call| call.service == "agents.harness/v1" && call.method == "answered");
        let all = calls.map(|call| serde_json::from_value::<Answered>(call.body.clone()).expect("answered"));
        all.map(|one| (one.id, one.failure)).collect()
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
