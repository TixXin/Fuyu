#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use agent_claude::Claude;
use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::agents::{Agents, AgentsV1, Key};
use fuyu_contracts_agents::jump::{FakeTerminals, Landed, TerminalsV1};
use fuyu_plugin::api::{BoxFuture, Caller, Point};
use fuyu_plugin::{Failure, Surface};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Banner;
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Reply, Told};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const SETTINGS: &str = "C:/home/.claude/settings.json";

pub struct World {
    pub fake: Fake<Claude>,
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

impl World {
    pub fn new(settings: Option<&str>) -> Self {
        let relay = Arc::new(FakeRelay::default());
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs { home: Some("C:\\home".to_owned()), ..KnownDirs::default() });
        if let Some(settings) = settings {
            fs.put(SETTINGS, settings);
        }
        Self::on(relay, fs)
    }

    pub fn on(relay: Arc<FakeRelay>, fs: Arc<FakeFs>) -> Self {
        fs.set_known(KnownDirs { home: Some("C:\\home".to_owned()), ..KnownDirs::default() });
        let (terminals, others) = (Arc::new(FakeTerminals::default()), Arc::new(Others::default()));
        let fake = Fake::new()
            .manifest(CARGO)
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

    pub fn card(&self) -> Banner {
        self.fake.banner("approval").expect("banner")
    }

    pub fn keys(&self) -> Vec<(String, String)> {
        let buttons = self.card().buttons.into_iter();
        buttons.map(|button| (button.label, button.shortcut)).collect()
    }

    pub fn press(&mut self, label: &str) {
        self.fake.click(&Surface::new(Point::Banner, "approval"), label);
    }

    pub fn texts(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.texts(&page)
    }

    pub fn shows(&mut self, words: &str) -> bool {
        self.texts().iter().any(|text| text.contains(words))
    }

    pub fn told(&mut self, body: Value) {
        let told = Told {
            channel: "status".to_owned(),
            args: vec!["claudeCode".to_owned()],
            body: body.to_string(),
            arrived_ms: 1,
            ..Told::default()
        };
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn ask(&mut self, id: &str, channel: &str, body: Value) {
        let asked = Asked {
            id: id.to_owned(),
            channel: channel.to_owned(),
            args: vec!["claudeCode".to_owned()],
            body: body.to_string(),
            digest: format!("digest-{id}"),
            ..Asked::default()
        };
        assert_eq!(self.fake.emit(RelayV1::asked(), &asked), 1);
    }

    pub fn rows(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.row_texts(&page, "sessions", 0, 10)
    }

    pub fn says(&mut self, event: &str, extra: Value) {
        let mut body = json!({ "session_id": "s", "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        self.told(body);
    }

    pub fn file(&self) -> String {
        String::from_utf8(self.fs.file(SETTINGS).expect("settings")).expect("utf-8")
    }

    pub fn remove_hooks(&mut self) {
        self.click("移除钩子");
        self.click("移除钩子");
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
