#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use agent_kimi::Kimi;
use fuyu_contracts_agents::Session;
use fuyu_contracts_agents::agents::{Agents, AgentsV1, Key};
use fuyu_contracts_agents::jump::{FakeTerminals, Landed, TerminalsV1};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Failure, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{Changed, FakeFs, FsV1, KnownDirs};
use fuyu_system_relay::{FakeRelay, RelayV1, Told};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const FOLDER: &str = "C:/home/.kimi-code";
pub const CONFIG: &str = "C:/home/.kimi-code/config.toml";
pub const BEGIN: &str = "# BEGIN fuyu next hooks";
pub const END: &str = "# END fuyu next hooks";
pub const COMMAND: &str = r#"if exist "C:\fuyu-home\bin\fuyu.exe" "C:\fuyu-home\bin\fuyu.exe" relay status kimiCode"#;
pub const NOW: u64 = 1_800_000_000_000;

pub struct World {
    pub fake: Fake<Kimi>,
    pub relay: Arc<FakeRelay>,
    pub fs: Arc<FakeFs>,
    pub timer: Arc<FakeTimer>,
    pub terminals: Arc<FakeTerminals>,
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

pub fn record(fs: &FakeFs, id: &str, state: Value, wire: &[Value]) {
    let dir = format!("{FOLDER}/sessions/ws/{id}");
    fs.put(&format!("{dir}/state.json"), state.to_string());
    if !wire.is_empty() {
        let lines: Vec<String> = wire.iter().map(Value::to_string).collect();
        fs.put(&format!("{dir}/agents/main/wire.jsonl"), format!("{}\n", lines.join("\n")));
    }
}

pub fn prompt(ago_ms: u64, text: &str) -> Value {
    json!({ "type": "turn.prompt", "agentId": "main", "time": NOW - ago_ms, "input": [{ "type": "text", "text": text }] })
}

pub fn ended(ago_ms: u64, reason: &str) -> Value {
    json!({ "type": "turn.ended", "agentId": "main", "time": NOW - ago_ms, "reason": reason })
}

impl World {
    pub fn new(config: Option<&str>) -> Self {
        let (relay, fs) = fakes(config);
        Self::on(relay, fs, None)
    }

    pub fn on(relay: Arc<FakeRelay>, fs: Arc<FakeFs>, state: Option<Value>) -> Self {
        Self::build(relay, fs, Fake::new(), state)
    }

    pub fn build(relay: Arc<FakeRelay>, fs: Arc<FakeFs>, mut fake: Fake<Kimi>, state: Option<Value>) -> Self {
        fake = fake.manifest(CARGO);
        if let Some(state) = state {
            fake = fake.state(state);
        }
        let (timer, terminals) = (Arc::new(FakeTimer::default()), Arc::new(FakeTerminals::default()));
        let fake = fake
            .serve::<RelayV1>(relay.clone())
            .serve::<FsV1>(fs.clone())
            .serve::<TimerV1>(timer.clone())
            .serve::<TerminalsV1>(terminals.clone())
            .serve::<AgentsV1>(Arc::new(Others::default()))
            .start();
        Self { fake, relay, fs, timer, terminals }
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

    pub fn has(&mut self, words: &str) -> bool {
        self.rows().iter().any(|text| text == words)
    }

    pub fn strip(&self) -> String {
        self.fake.trail("status").map(|trail| trail.text).unwrap_or_default()
    }

    pub fn says(&mut self, event: &str, extra: Value) {
        self.says_of("s", event, extra);
    }

    pub fn says_of(&mut self, session: &str, event: &str, extra: Value) {
        let mut body = json!({ "session_id": session, "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        let told = Told {
            channel: "status".to_owned(),
            args: vec!["kimiCode".to_owned()],
            body: body.to_string(),
            arrived_ms: 1,
            ..Told::default()
        };
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    pub fn disk_changed(&mut self) -> usize {
        let changed = Changed { path: format!("{FOLDER}/sessions"), changes: Vec::new(), gone: false };
        self.fake.emit(FsV1::changed(), &changed)
    }

    pub fn file(&self) -> String {
        String::from_utf8(self.fs.file(CONFIG).expect("config")).expect("utf-8")
    }

    pub fn commands(&self, event: &str) -> Vec<String> {
        let config: toml::Table = toml::from_str(self.file().trim_start_matches('\u{feff}')).expect("toml");
        let hooks = config.get("hooks").and_then(toml::Value::as_array).cloned().unwrap_or_default();
        hooks
            .iter()
            .filter(|hook| hook.get("event").and_then(toml::Value::as_str) == Some(event))
            .filter_map(|hook| hook.get("command").and_then(toml::Value::as_str).map(str::to_owned))
            .collect()
    }
}
