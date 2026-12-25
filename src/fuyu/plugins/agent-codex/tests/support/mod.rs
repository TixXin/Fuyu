#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use agent_codex::Codex;
use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::agents::{Agents, AgentsV1, Key};
use fuyu_contracts_agents::jump::{FakeTerminals, Landed, TerminalsV1};
use fuyu_plugin::api::{BoxFuture, Caller, Point};
use fuyu_plugin::{Failure, Surface};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Banner;
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Told};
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
    pub terminals: Arc<FakeTerminals>,
    pub others: Arc<Others>,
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
        Self::on(relay, fs, None)
    }

    pub fn on(relay: Arc<FakeRelay>, fs: Arc<FakeFs>, state: Option<Value>) -> Self {
        let mut fake = Fake::new().manifest(CARGO);
        if let Some(state) = state {
            fake = fake.state(state);
        }
        let (terminals, others) = (Arc::new(FakeTerminals::default()), Arc::new(Others::default()));
        let fake = fake
            .serve::<RelayV1>(relay.clone())
            .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
            .serve::<FsV1>(fs.clone())
            .serve::<TerminalsV1>(terminals.clone())
            .serve::<AgentsV1>(others.clone())
            .start();
        Self { fake, relay, fs, terminals, others }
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

    pub fn card(&self) -> Banner {
        self.fake.banner("approval").expect("banner")
    }

    pub fn press(&mut self, label: &str) {
        self.fake.click(&Surface::new(Point::Banner, "approval"), label);
    }

    pub fn look_again(&mut self) {
        let page = self.page();
        self.fake.hide(&page);
        self.fake.show(&page);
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

    pub fn told(&mut self, body: Value) {
        let told = Told {
            channel: "status".to_owned(),
            args: vec!["codex".to_owned()],
            body: body.to_string(),
            arrived_ms: 1,
            ..Told::default()
        };
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn says(&mut self, event: &str, extra: Value) {
        let mut body = json!({ "session_id": "s", "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        self.told(body);
    }

    pub fn ask(&mut self, id: &str, body: Value) {
        let asked = Asked {
            id: id.to_owned(),
            channel: "approval".to_owned(),
            args: vec!["codex".to_owned()],
            body: body.to_string(),
            digest: format!("digest-{id}"),
            ..Asked::default()
        };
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
