#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use agent_droid::Droid;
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
pub const FOLDER: &str = "C:/home/.factory";
pub const CONFIG: &str = "C:/home/.factory/settings.json";
pub const COMMAND: &str = "'C:/fuyu-home/bin/fuyu.exe' relay status droid";
pub const APPROVAL: &str = "'C:/fuyu-home/bin/fuyu.exe' relay approval droid";

pub struct World {
    pub fake: Fake<Droid>,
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

pub fn fakes(config: Option<&str>) -> (Arc<FakeRelay>, Arc<FakeFs>) {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:\\home".to_owned()), ..KnownDirs::default() });
    if let Some(config) = config {
        fs.put(CONFIG, config);
    }
    (relay, fs)
}

impl World {
    pub fn new(config: Option<&str>) -> Self {
        let (relay, fs) = fakes(config);
        Self::on(relay, fs, Fake::new())
    }

    pub fn on(relay: Arc<FakeRelay>, fs: Arc<FakeFs>, fake: Fake<Droid>) -> Self {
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

    pub fn says(&mut self, event: &str, extra: Value) {
        let mut body = json!({ "session_id": "s", "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        let told = Told {
            channel: "status".to_owned(),
            args: vec!["droid".to_owned()],
            body: body.to_string(),
            arrived_ms: 1,
            ..Told::default()
        };
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn ask(&mut self, id: &str, body: Value) {
        let asked = Asked {
            id: id.to_owned(),
            channel: "approval".to_owned(),
            args: vec!["droid".to_owned()],
            body: body.to_string(),
            digest: format!("digest-{id}"),
            ..Asked::default()
        };
        assert_eq!(self.fake.emit(RelayV1::asked(), &asked), 1);
    }

    pub fn file(&self) -> String {
        String::from_utf8(self.fs.file(CONFIG).expect("config")).expect("utf-8")
    }

    pub fn commands(&self, path: &str, event: &str) -> Vec<String> {
        let text = String::from_utf8(self.fs.file(path).expect("file")).expect("utf-8");
        let config: Value = serde_json::from_str(&text).expect("json");
        let events = if config["hooks"].is_object() { &config["hooks"] } else { &config };
        let groups = events[event].as_array().cloned().unwrap_or_default();
        let hooks = groups.iter().flat_map(|group| group["hooks"].as_array().cloned().unwrap_or_default());
        hooks.filter_map(|hook| hook["command"].as_str().map(str::to_owned)).collect()
    }
}
