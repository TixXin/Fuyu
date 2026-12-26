#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use agent_qoder::QoderDesk;
use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::agents::{Agents, AgentsV1, Key};
use fuyu_contracts_agents::jump::{FakeTerminals, Landed, TerminalsV1};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Failure, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Told};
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

#[derive(Default)]
pub struct Others(pub Mutex<Vec<Session>>);

impl Agents for Others {
    fn sessions(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Session>, Failure>> {
        let sessions = self.0.lock().expect("others").clone();
        Box::pin(async move { Ok(sessions) })
    }

    fn open(&self, _: Caller, _: Key) -> BoxFuture<'_, Result<Landed, Failure>> {
        Box::pin(async { Ok(Landed::default()) })
    }
}

pub fn fakes(files: &[(&str, &str)]) -> (Arc<FakeRelay>, Arc<FakeFs>) {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:\\home".to_owned()), ..KnownDirs::default() });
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
            .serve::<TerminalsV1>(Arc::new(FakeTerminals::default()))
            .serve::<AgentsV1>(Arc::new(Others::default()))
            .start();
        Self { fake, relay, fs }
    }

    pub fn page(&self) -> Surface {
        Surface::page("sessions")
    }

    pub fn click(&mut self, label: &str) {
        let page = self.page();
        self.fake.click(&page, label);
    }

    pub fn twice(&mut self, label: &str) {
        self.click(label);
        self.click(label);
    }

    pub fn texts(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.texts(&page)
    }

    pub fn shows(&mut self, words: &str) -> bool {
        self.texts().iter().any(|text| text.contains(words))
    }

    pub fn rows(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.row_texts(&page, "sessions", 0, 10)
    }

    pub fn has(&mut self, words: &str) -> bool {
        self.rows().iter().any(|text| text == words)
    }

    pub fn strip(&self) -> String {
        self.fake.trail("status").map(|trail| trail.text).unwrap_or_default()
    }

    pub fn says(&mut self, agent: &str, event: &str, extra: Value) {
        let mut body = json!({ "session_id": agent, "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        let told = Told {
            channel: "status".to_owned(),
            args: vec![agent.to_owned()],
            body: body.to_string(),
            arrived_ms: 1,
            ..Told::default()
        };
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn ask(&mut self, agent: &str, id: &str, body: Value) {
        let asked = Asked {
            id: id.to_owned(),
            channel: "approval".to_owned(),
            args: vec![agent.to_owned()],
            body: body.to_string(),
            digest: format!("digest-{id}"),
            ..Asked::default()
        };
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
