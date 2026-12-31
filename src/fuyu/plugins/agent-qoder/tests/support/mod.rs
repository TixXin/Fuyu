#![allow(dead_code)]

use std::sync::Arc;

use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::approvals::{Approval, Decide, Verdict};
use fuyu_contracts_agents::harness::{About, Answered, Approvals, HarnessV1, Hooks, Put, Rules, Setup, Wish};
use agent_qoder::QoderDesk;
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Shown, Told};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const CONFIG: &str = "C:/home/.qoder/settings.json";
pub const CN_CONFIG: &str = "C:/home/.qoder-cn/settings.json";
pub const BUDDY_CONFIG: &str = "C:/home/.codebuddy/settings.json";
pub const QWEN_CONFIG: &str = "C:/home/.qwen/settings.json";
pub const COMMAND: &str = "'C:/fuyu-home/bin/fuyu.exe' relay status qoder";
pub const APPROVAL: &str = "'C:/fuyu-home/bin/fuyu.exe' relay approval qoder";

pub struct World {
    pub fake: Fake<QoderDesk>,
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
}

pub fn fakes(files: &[(&str, &str)]) -> (Arc<FakeRelay>, Arc<FakeFs>) {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs::new().with_home(Some("C:\\home".to_owned())));
    for (path, text) in files {
        fs.put(path, *text);
    }
    (relay, fs)
}

impl World {
    pub fn new(files: &[(&str, &str)]) -> Self {
        let (relay, fs) = fakes(files);
        Self::on(relay, fs, Fake::new())
    }

    pub fn on(relay: Arc<FakeRelay>, fs: Arc<FakeFs>, fake: Fake<QoderDesk>) -> Self {
        let fake = fake
            .manifest(CARGO)
            .serve::<RelayV1>(relay.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .serve::<FsV1>(fs.clone())
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .start();
        let mut world = Self { fake, relay, fs };
        world.rules(true);
        world
    }

    pub fn says(&mut self, agent: &str, event: &str, extra: Value) {
        let mut body = json!({ "session_id": agent, "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        let told = Told::new()
            .with_channel("status".to_owned())
            .with_args(vec![agent.to_owned()])
            .with_body(body.to_string())
            .with_arrived_ms(1);
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn ask(&mut self, agent: &str, id: &str, body: Value) {
        let asked = Asked::new()
            .with_id(id.to_owned())
            .with_channel("approval".to_owned())
            .with_args(vec![agent.to_owned()])
            .with_body(body.to_string())
            .with_digest(format!("digest-{id}"));
        assert_eq!(self.fake.emit(RelayV1::asked(), &asked), 1);
    }

    pub fn text(&self, path: &str) -> Option<String> {
        self.fs.file(path).map(|bytes| String::from_utf8(bytes).expect("utf-8"))
    }

    pub fn commands(&self, path: &str, event: &str) -> Vec<String> {
        let config: Value = serde_json::from_str(&self.text(path).expect("file")).expect("json");
        let groups = config["hooks"][event].as_array().cloned().unwrap_or_default();
        let hooks = groups.iter().flat_map(|group| group["hooks"].as_array().cloned().unwrap_or_default());
        hooks.filter_map(|hook| hook["command"].as_str().map(str::to_owned)).collect()
    }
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
