#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use agent_usage::Limits;
use fuyu_plugin::Surface;
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out, Point};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Banner, Trail};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::db::{DbV1, FakeDb};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_data::text::{FakeText, TextV1};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::process::{FakeProcess, Info, Output, ProcessV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::{
    net::{Chunk, Net, NetV1, Request, Validators},
    sockets::{FakeSockets, Listener, SocketsV1},
};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const NOW: i64 = 1_800_000_000_000;
pub const PROXY: &str = "http://127.0.0.1:7890";
pub const HUD: &str = "C:/home/.claude/plugins/claude-hud/config.json";
pub const SNAPSHOT: &str = "C:/home/hud.json";
pub const CREDENTIALS: &str = "C:/home/.claude/.credentials.json";

#[derive(Default)]
pub struct Web {
    routes: Mutex<Vec<(String, u16, String)>>,
    asked: Mutex<Vec<Request>>,
    proxy: Mutex<Option<String>>,
}

impl Web {
    pub fn route(&self, part: &str, status: u16, body: &str) {
        let mut routes = self.routes.lock().expect("routes");
        routes.retain(|(known, _, _)| known != part);
        routes.push((part.to_owned(), status, body.to_owned()));
    }

    pub fn asked(&self) -> Vec<Request> {
        self.asked.lock().expect("asked").clone()
    }

    pub fn go_through(&self, proxy: Option<&str>) {
        *self.proxy.lock().expect("proxy") = proxy.map(str::to_owned);
    }
}

impl Net for Web {
    fn request(
        &self,
        _caller: Caller,
        request: Request,
        out: Out<Chunk>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let found = self
            .routes
            .lock()
            .expect("routes")
            .iter()
            .find(|(part, _, _)| request.url.contains(part.as_str()))
            .cloned();
        self.asked.lock().expect("asked").push(request);
        Box::pin(async move {
            let Some((_, status, body)) = found else {
                return Err(Failure::new("unreachable", "offline"));
            };
            let head = Chunk::Head {
                status,
                url: String::new(),
                headers: Vec::new(),
                not_modified: false,
                validators: Validators::default(),
            };
            out.send(&head)?;
            out.send(&Chunk::Text { text: body })
        })
    }

    fn proxy_for(
        &self,
        _caller: Caller,
        _url: String,
    ) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        let proxy = self.proxy.lock().expect("proxy").clone();
        Box::pin(async move { Ok(proxy) })
    }
}

pub struct Stage {
    pub fs: Arc<FakeFs>,
    pub db: Arc<FakeDb>,
    pub net: Arc<Web>,
    pub process: Arc<FakeProcess>,
    pub sockets: Arc<FakeSockets>,
    pub shell: Arc<FakeShellIntegration>,
    pub secrets: Arc<FakeSecrets>,
    pub timer: Arc<FakeTimer>,
    pub clipboard: Arc<FakeClipboard>,
    pub legacy: Arc<FakeLegacy>,
    parser: bool,
    settings: Vec<(&'static str, Value)>,
    system: Option<&'static str>,
    state: Option<Value>,
    unanswered: bool,
}

impl Stage {
    pub fn new() -> Self {
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs {
            home: Some("C:\\home".to_owned()),
            temp: Some("C:\\temp".to_owned()),
            ..KnownDirs::default()
        });
        let process = Arc::new(FakeProcess::default());
        process.set_login_env(BTreeMap::new());
        let net = Arc::new(Web::default());
        net.go_through(Some(PROXY));
        Self {
            fs,
            db: Arc::default(),
            net,
            sockets: Arc::default(),
            process,
            shell: Arc::default(),
            secrets: Arc::default(),
            timer: Arc::default(),
            clipboard: Arc::default(),
            legacy: Arc::default(),
            parser: true,
            settings: Vec::new(),
            system: None,
            state: None,
            unanswered: false,
        }
    }

    pub fn system(mut self, name: &'static str) -> Self {
        self.system = Some(name);
        self
    }

    pub fn state(mut self, value: Value) -> Self {
        self.state = Some(value);
        self
    }

    pub fn set(mut self, key: &'static str, value: impl Into<Value>) -> Self {
        self.settings.push((key, value.into()));
        self
    }

    pub fn file(self, path: &str, content: impl Into<Vec<u8>>) -> Self {
        self.fs.put(path, content);
        self
    }

    pub fn answer(self, part: &str, status: u16, body: &str) -> Self {
        self.net.route(part, status, body);
        self
    }

    pub fn hud(self, five: f64, seven: f64, updated: &str) -> Self {
        let snapshot = json!({
            "updated_at": updated,
            "five_hour": { "used_percentage": five, "resets_at": "2027-01-15T10:30:00Z" },
            "seven_day": { "used_percentage": seven, "resets_at": "2027-01-18T08:00:00Z" },
            "balance_label": "Max 20x",
        });
        let config = json!({ "display": { "externalUsagePath": "~/hud.json" } });
        self.file(HUD, config.to_string())
            .file(SNAPSHOT, snapshot.to_string())
    }

    pub fn without_parser(mut self) -> Self {
        self.parser = false;
        self
    }

    pub fn leave_net_unanswered(mut self) -> Self {
        self.unanswered = true;
        self
    }

    pub fn start(self) -> World {
        let mut fake = Fake::<Limits>::new()
            .manifest(CARGO)
            .data_dir("C:/data")
            .serve::<FsV1>(self.fs.clone())
            .serve::<DbV1>(self.db.clone())
            .serve::<ProcessV1>(self.process.clone())
            .serve::<SocketsV1>(self.sockets.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<LegacyV1>(self.legacy.clone());
        if self.parser {
            fake = fake.serve::<TextV1>(Arc::new(FakeText::default()));
        }
        if let Some(system) = self.system {
            fake = fake.system(system);
        }
        if let Some(state) = self.state.clone() {
            fake = fake.state(state);
        }
        if !self.unanswered {
            fake = fake.serve::<NetV1>(self.net.clone());
        }
        for (key, value) in self.settings.clone() {
            fake = fake.setting(key, value);
        }
        World {
            fake: fake.start(),
            stage: self,
        }
    }
}

pub struct World {
    pub fake: Fake<Limits>,
    pub stage: Stage,
}

impl World {
    pub fn page() -> Surface {
        Surface::page("usage")
    }

    pub fn texts(&mut self) -> Vec<String> {
        self.fake.texts(&Self::page())
    }

    pub fn shows(&mut self, words: &str) -> bool {
        self.texts().iter().any(|text| text.contains(words))
    }

    pub fn click_row(&mut self, row: &str) {
        self.fake.fill(&Self::page(), row, Value::Null);
    }

    pub fn click(&mut self, label: &str) {
        self.fake.click(&Self::page(), label);
    }

    pub fn later(&mut self, ms: u64) {
        self.fake.pass(ms);
        let at = i64::try_from(self.fake.now()).expect("time");
        let due = Due {
            id: "tick".to_owned(),
            seq: 1,
            due_ms: at,
            fired_ms: at,
            missed: false,
        };
        assert_eq!(self.fake.emit(TimerV1::due(), &due), 1);
    }

    pub fn banner(&self) -> Option<Banner> {
        self.fake.banner("alert")
    }

    pub fn trail(&self) -> Option<Trail> {
        self.fake.trail("bar")
    }

    pub fn dismiss(&mut self) {
        self.fake
            .click(&Surface::new(Point::Banner, "alert"), "知道了");
    }

    pub fn asked(&self) -> Vec<Request> {
        self.stage.net.asked()
    }

    pub fn urls(&self) -> Vec<String> {
        self.asked()
            .into_iter()
            .map(|request| request.url)
            .collect()
    }
}

pub fn listener(pid: u32, address: &str) -> Listener {
    Listener {
        pid,
        address: address.to_owned(),
    }
}

pub fn env_of(printed: &str) -> BTreeMap<String, String> {
    printed
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

pub fn printed(stdout: &str) -> Output {
    Output {
        code: Some(0),
        stdout: stdout.to_owned(),
        ..Output::default()
    }
}

pub fn program(pid: u32, name: &str, args: &[&str]) -> Info {
    Info {
        pid,
        parent: 1,
        name: name.to_owned(),
        path: None,
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        env: Default::default(),
        tty: None,
        started: None,
    }
}

pub fn credentials(token: &str, expires: i64) -> String {
    json!({ "claudeAiOauth": { "accessToken": token, "refreshToken": "never-read", "expiresAt": expires } }).to_string()
}

pub fn usage_body(five: f64, seven: f64) -> String {
    json!({
        "five_hour": { "utilization": five, "resets_at": "2027-01-15T11:00:00Z" },
        "seven_day": { "utilization": seven, "resets_at": "2027-01-19T08:00:00Z" },
    })
    .to_string()
}

pub fn rollout(five: f64, seven: f64) -> String {
    let line = json!({
        "timestamp": "2027-01-15T07:59:00Z",
        "payload": {
            "type": "token_count",
            "rate_limits": {
                "plan_type": "plus",
                "primary": { "used_percent": five, "window_minutes": 300, "resets_in_seconds": 3600 },
                "secondary": { "used_percent": seven, "window_minutes": 10080, "resets_in_seconds": 200000 },
            },
        },
    });
    format!("{line}\n")
}
