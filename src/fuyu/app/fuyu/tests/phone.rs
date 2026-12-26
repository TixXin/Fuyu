use std::{
    io::{BufRead, BufReader, Write},
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use app_kernel::{Kernel, Limits, News, Options, Package, Patience, Status, Which, Why};
use app_sandbox::Sandbox;
use app_system_all as system;
use app_system_base::timer::DueSink;
use app_system_machine::secrets::{MemoryVault, Secrets, SecretsService};
use fuyu_api::{Point, Surface, UserAct};
use fuyu_system_base::timer::{Due, Notice};
use fuyu_system_input::clipboard::{ClipboardV1, Data, FakeClipboard};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::secrets::SecretsV1;
use fuyu_view::Action;
use serde_json::{Value, json};

const PHONE: &str = "phone-test-0001";

struct NoBell;

impl DueSink for NoBell {
    fn due(&self, _: &str, _: &Due, _: &Notice) {}

    fn dismiss(&self, _: &str, _: &str) {}
}

struct Phone {
    node: Child,
    asks: ChildStdin,
    answers: BufReader<ChildStdout>,
}

impl Phone {
    fn new() -> Self {
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/phone/phone.mjs");
        let mut node = Command::new("node");
        let node = node.arg(script).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut node = node.spawn().expect("node runs");
        let asks = node.stdin.take().expect("piped");
        let answers = BufReader::new(node.stdout.take().expect("piped"));
        Self { node, asks, answers }
    }

    fn tries(&mut self, what: &Value) -> Result<Value, String> {
        writeln!(self.asks, "{what}").expect("the phone listens");
        let mut line = String::new();
        self.answers.read_line(&mut line).expect("the phone answers");
        let answer: Value = serde_json::from_str(&line).expect("an answer");
        match answer.get("error") {
            Some(error) => Err(error.as_str().unwrap_or("?").to_owned()),
            None => Ok(answer["ok"].clone()),
        }
    }

    fn does(&mut self, what: &Value) -> Value {
        self.tries(what).unwrap_or_else(|error| panic!("{}: {error}", what["do"]))
    }

    fn asks_about(&mut self) {
        let about = self.does(&json!({ "do": "ask", "method": "desktop.about" }));
        assert_eq!(about["protocol"], 1, "{about}");
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = self.node.kill();
        let _ = self.node.wait();
    }
}

struct Computer {
    _home: tempfile::TempDir,
    package: PathBuf,
    id: Arc<str>,
    runtime: tokio::runtime::Runtime,
    kernel: Arc<Kernel>,
    sandbox: Arc<Sandbox>,
    clipboard: Arc<FakeClipboard>,
    news: Arc<Mutex<Vec<String>>>,
}

impl Computer {
    fn new() -> Self {
        let package = PathBuf::from(std::env::var_os("FUYU_TEST_PLUGINS").expect("FUYU_TEST_PLUGINS is set")).join("mobile-bridge");
        let id = Package::read(&package).expect("a packaged plugin").id;
        let home = tempfile::tempdir().expect("a folder");
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime");
        let sandbox = Arc::new(Sandbox::new(app_sandbox::Options {
            program: env!("CARGO_BIN_EXE_fuyu").into(),
            args: vec!["--plugins".into()],
            reopen: None,
            note: Arc::new(|line| eprintln!("{line}")),
        }));
        let news: Arc<Mutex<Vec<String>>> = Arc::default();
        let hears = Arc::clone(&news);
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("plugins"),
            runner: sandbox.clone(),
            tells: Arc::new(move |told: News| {
                if let News::Status { .. } | News::Trouble { .. } = &told {
                    eprintln!("{told:?}");
                    hears.lock().unwrap().push(format!("{told:?}"));
                }
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 480),
            fallback: Default::default(),
            limits: Limits::default(),
            runtime: runtime.handle().clone(),
        }));
        let clipboard = Arc::new(FakeClipboard::default());
        {
            let _inside = runtime.enter();
            let root = home.path().join("data");
            let folder = Arc::new(move |plugin: &str| root.join(plugin));
            let secrets = Secrets::new(Arc::new(MemoryVault::default()), home.path(), "test.", Arc::new(|_| {}));
            system::timer(&kernel, home.path().join("timers.json"), Arc::new(NoBell)).expect("timers");
            let blobs = system::blob(&kernel, home.path().join("blobs"), folder.clone()).expect("blobs");
            system::fs(&kernel, folder.clone(), blobs.clone()).expect("files");
            system::image(&kernel, folder.clone(), blobs.clone()).expect("pictures");
            system::crypto(&kernel, secrets.clone()).expect("keys");
            let net = system::net(&kernel, "test", folder, Some(blobs), Some(secrets.clone())).expect("the network");
            system::links(&kernel, &net, Ipv4Addr::LOCALHOST).expect("links");
            let (service, board) = (Arc::new(SecretsService(secrets)), clipboard.clone());
            let provided = kernel.system("stand-ins", |_| {}, move |ctx| {
                ctx.provide::<SecretsV1>(service);
                ctx.provide::<ClipboardV1>(board);
                ctx.provide::<LegacyV1>(Arc::new(FakeLegacy::default()));
                Ok(())
            });
            provided.expect("stand-ins");
        }
        runtime.block_on(kernel.start(Which::All));
        let computer = Self { _home: home, package, id, runtime, kernel, sandbox, clipboard, news };
        computer.installs();
        computer
    }

    fn installs(&self) {
        let installed = self.kernel.install(self.package.clone(), true, Patience::User);
        self.runtime.block_on(installed).expect("installed");
        self.until("the plugin running", |computer| computer.kernel.status(&computer.id) == Some(Status::Running));
    }

    fn sets(&self, key: &str, value: Value) {
        self.kernel.set(&self.id, key, Some(value)).expect("a setting");
    }

    fn acts(&self, action: &Value) {
        let act = UserAct { action: Action(action.to_string()), ..UserAct::default() };
        self.kernel.act(&self.id, Surface::new(Point::Settings, "phone"), act);
    }

    fn until(&self, what: &str, ready: impl Fn(&Self) -> bool) {
        let began = Instant::now();
        while !ready(self) {
            let late = began.elapsed() > Duration::from_secs(40);
            assert!(!late, "{what} did not happen: {:#?}", self.news.lock().unwrap());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn code(&self) -> String {
        self.clipboard.copy(Default::default(), false);
        self.acts(&json!("Pair"));
        let copied = |computer: &Self| match computer.clipboard.content().text {
            Some(Data::Inline(text)) if text.starts_with("fuyu-pair:1:") => Some(text),
            _ => None,
        };
        self.until("a pairing code", |computer| {
            computer.acts(&json!("CopyCode"));
            std::thread::sleep(Duration::from_millis(50));
            copied(computer).is_some()
        });
        copied(self).expect("copied")
    }

    fn listened_on(&self) -> Vec<u16> {
        let traces = self.kernel.traces(&self.id);
        let ports = traces.iter().filter_map(|trace| trace.what.strip_prefix("127.0.0.1:")?.parse().ok());
        ports.collect()
    }

    fn closes(self) {
        self.runtime.block_on(self.kernel.close());
        self.sandbox.close();
    }
}

fn is_free(port: u16) -> bool {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
}

#[test]
#[ignore = "needs node and FUYU_TEST_PLUGINS, a folder holding a packaged mobile-bridge"]
fn the_client_of_the_phone_app_pairs_and_stays_while_the_plugin_is_renewed_and_crashes() {
    let computer = Computer::new();
    let mut phone = Phone::new();
    let relay = phone.does(&json!({ "do": "relay" }));
    computer.sets("enabled", json!(true));
    std::thread::sleep(Duration::from_secs(1));
    assert!(computer.listened_on().is_empty(), "a port was open before a phone was expected");

    let code = computer.code();
    let port = *computer.listened_on().last().expect("a port");
    let paired = phone.does(&json!({ "do": "pair", "code": code, "kind": "lan", "id": PHONE }));
    assert_eq!(paired["kind"], "lan");
    phone.asks_about();
    let unknown = phone.tries(&json!({ "do": "ask", "method": "nope.missing" }));
    assert_eq!(unknown.unwrap_err(), "UNKNOWN_METHOD");

    computer.installs();
    phone.asks_about();
    phone.asks_about();
    computer.sandbox.kill_all();
    phone.asks_about();
    phone.asks_about();
    assert_eq!(phone.does(&json!({ "do": "connected" })), true);
    assert_eq!(computer.listened_on().len(), 1, "the port was opened again");

    computer.sets("relayUrl", relay);
    computer.sets("relay", json!(true));
    let mut over_relay = || {
        phone.does(&json!({ "do": "leave" }));
        phone.does(&json!({ "do": "again", "kind": "lan" }));
        let known = phone.does(&json!({ "do": "again", "kind": "lan" }));
        assert!(known["room"].is_string(), "no room on the relay");
        phone.tries(&json!({ "do": "again", "kind": "relay" }))
    };
    let began = Instant::now();
    let joined = loop {
        match over_relay() {
            Ok(joined) => break joined,
            Err(error) => assert!(began.elapsed() < Duration::from_secs(40), "{error}"),
        }
    };
    assert_eq!(joined["kind"], "relay");
    phone.asks_about();
    computer.installs();
    phone.asks_about();
    computer.sandbox.kill_all();
    phone.asks_about();
    assert_eq!(phone.does(&json!({ "do": "connected" })), true);

    computer.acts(&json!({ "Revoke": PHONE }));
    computer.until("the port closed", |_| is_free(port));
    assert!(phone.tries(&json!({ "do": "again", "kind": "lan" })).is_err());

    let code = computer.code();
    phone.does(&json!({ "do": "pair", "code": code, "kind": "relay", "id": PHONE }));
    phone.asks_about();
    let used = phone.tries(&json!({ "do": "pair", "code": code, "kind": "relay", "id": "phone-test-0002" }));
    assert!(used.is_err(), "a used code paired again");
    let port = *computer.listened_on().last().expect("a port");
    computer.runtime.block_on(computer.kernel.turn_off(&computer.id, Why::User)).expect("turned off");
    computer.until("the port closed", |_| is_free(port));
    computer.closes();
}
