use std::{
    io::{BufRead, BufReader, Write},
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use app_kernel::{Kernel, Limits, News, Options, Package, Patience, Status, Which, Why};
use app_sandbox::Sandbox;
use app_system_all as system;
use app_system_all::Phones;
use app_system_base::timer::DueSink;
use app_system_machine::secrets::{MemoryVault, Secrets, SecretsService};
use fuyu_api::{Point, Surface, UserAct};
use fuyu_relay::{Client, Endpoint, Outcome, Request, VERSION, new_id};
use fuyu_system_base::timer::{Due, Notice};
use fuyu_system_input::clipboard::{ClipboardV1, Data, FakeClipboard};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::secrets::SecretsV1;
use fuyu_view::Action;
use serde_json::{Value, json};

const PHONE: &str = "phone-test-0001";
const LIST: &str = "agents";
const HOLDER: &str = "agent-claude";
const ROLES: &str = include_str!("../../packaging/phone-approvals.json");
const COMMAND: &str = "echo a-command-to-allow";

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

    fn sees_the_request(&mut self) -> Value {
        let began = Instant::now();
        loop {
            let listed = self.does(&json!({ "do": "ask", "method": "approvals.list" }));
            if let Some(one) = listed["approvals"].as_array().and_then(|all| all.first()) {
                assert_eq!(one["toolInput"], json!({ "command": COMMAND }), "{one}");
                assert_eq!(one["canDecide"], true);
                return one["id"].clone();
            }
            assert!(began.elapsed() < Duration::from_secs(20), "the phone sees no request");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn decides(&mut self, id: &Value, decision: &str) -> Result<Value, String> {
        self.tries(&json!({ "do": "ask", "method": "approvals.decide", "params": { "id": id, "decision": decision } }))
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
    home: tempfile::TempDir,
    phones: Phones,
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
        let phones = {
            let _inside = runtime.enter();
            let root = home.path().join("data");
            let folder = Arc::new(move |plugin: &str| root.join(plugin));
            let secrets = Secrets::new(Arc::new(MemoryVault::default()), home.path(), "test.", Arc::new(|_| {}));
            system::timer(&kernel, home.path().join("timers.json"), Arc::new(NoBell)).expect("timers");
            let blobs = system::blob(&kernel, home.path().join("blobs"), folder.clone()).expect("blobs");
            system::fs(&kernel, folder.clone(), blobs.clone()).expect("files");
            system::image(&kernel, folder.clone(), blobs.clone()).expect("pictures");
            let roles: system::Roles = serde_json::from_str(ROLES).expect("who is who");
            assert_eq!(roles.phone, *id);
            let phones = system::phones(&kernel, Some(secrets.clone()), roles, package.parent().map(Into::into));
            system::crypto(&kernel, secrets.clone(), phones.clone()).expect("keys");
            let setup = system::RelaySetup {
                home: home.path().to_owned(),
                program: std::env::current_exe().expect("this program"),
                bundled: None,
                patience: Duration::from_secs(120),
                grace: Duration::from_secs(20),
                phones: phones.clone(),
            };
            system::relay(&kernel, setup).expect("hooks");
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
            phones
        };
        runtime.block_on(kernel.start(Which::All));
        let computer = Self { home, phones, package, id, runtime, kernel, sandbox, clipboard, news };
        computer.installs();
        computer
    }

    fn installs(&self) {
        self.installs_from(self.package.clone());
    }

    fn installs_from(&self, package: PathBuf) {
        let id = Package::read(&package).expect("a packaged plugin").id;
        self.runtime.block_on(self.kernel.install(package, true, Patience::User)).expect("installed");
        self.until("the plugin running", |computer| computer.kernel.status(&id) == Some(Status::Running));
    }

    fn installs_beside(&self, name: &str) {
        self.installs_from(self.package.with_file_name(name));
    }

    fn asks_to_run(&self) -> JoinHandle<Outcome> {
        let body = json!({
            "session_id": "s", "cwd": "C:/work", "hook_event_name": "PermissionRequest",
            "tool_name": "Bash", "tool_input": { "command": COMMAND },
        });
        let request = Request {
            version: VERSION,
            id: new_id().expect("an id"),
            channel: "approval".to_owned(),
            args: vec!["claudeCode".to_owned()],
            wait: true,
            body: body.to_string().into_bytes(),
            ..Request::default()
        };
        let endpoint = Endpoint::new(self.home.path());
        std::thread::spawn(move || Client::new(endpoint).send(&request))
    }

    fn lets_allow(&self, may: bool) {
        let phone = self.phones.list().expect("the phones").pop().expect("a phone");
        assert_eq!(phone.name, "Test phone");
        self.phones.let_allow(&phone.public, may).expect("kept");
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

fn said(outcome: JoinHandle<Outcome>) -> String {
    match outcome.join().expect("the hook ends") {
        Outcome::Answer(answer) => String::from_utf8(answer).expect("words"),
        other => panic!("{other:?}"),
    }
}

#[test]
#[ignore = "needs node and FUYU_TEST_PLUGINS, a folder holding mobile-bridge, agents and agent-claude, packaged"]
fn a_tap_on_a_phone_the_user_ticked_allows_one_request_and_every_other_is_refused() {
    let computer = Computer::new();
    computer.installs_beside(LIST);
    computer.installs_beside(HOLDER);
    computer.sets("enabled", json!(true));
    std::thread::sleep(Duration::from_secs(1));
    let mut phone = Phone::new();
    let code = computer.code();
    phone.does(&json!({ "do": "pair", "code": code, "kind": "lan", "id": PHONE }));
    computer.until("the phone in the list", |computer| computer.phones.list().is_ok_and(|all| all.len() == 1));

    let waits = computer.asks_to_run();
    let id = phone.sees_the_request();
    assert_eq!(phone.decides(&id, "allow").unwrap_err(), "PERMISSION_DENIED");
    assert!(!waits.is_finished());
    computer.lets_allow(true);
    let other = json!(id.as_u64().expect("a number") + 1);
    assert_eq!(phone.decides(&other, "allow").unwrap_err(), "NOT_FOUND");
    assert_eq!(phone.decides(&id, "allow").expect("allowed")["accepted"], true);
    let answer = said(waits);
    assert!(answer.contains("allow"), "{answer}");
    let noted = || {
        let traces = computer.kernel.traces(&computer.id).into_iter();
        let allowed = traces.filter(|trace| trace.what.starts_with("phone-allow claudeCode approval Test phone ("));
        allowed.map(|trace| trace.times).sum::<u64>()
    };
    assert_eq!(noted(), 1);

    computer.sandbox.kill_all();
    let waits = computer.asks_to_run();
    let id = phone.sees_the_request();
    assert_eq!(phone.decides(&id, "allow").expect("allowed after a crash")["accepted"], true);
    assert!(said(waits).contains("allow"));
    assert_eq!(noted(), 2);

    let copy = computer.home.path().join("copy");
    std::fs::create_dir(&copy).expect("a folder");
    copy_folder(&computer.package.with_file_name(LIST), &copy);
    let manifest = std::fs::read_to_string(copy.join("plugin.toml")).expect("the manifest");
    std::fs::write(copy.join("plugin.toml"), manifest + "\n").expect("written");
    computer.installs_from(copy);
    let waits = computer.asks_to_run();
    let id = phone.sees_the_request();
    for decision in ["allow", "deny"] {
        assert_eq!(phone.decides(&id, decision).unwrap_err(), "PERMISSION_DENIED", "{decision}");
    }
    assert!(!waits.is_finished());
    computer.installs_beside(LIST);
    let id = phone.sees_the_request();
    computer.lets_allow(false);
    assert_eq!(phone.decides(&id, "allow").unwrap_err(), "PERMISSION_DENIED");
    assert_eq!(phone.decides(&id, "deny").expect("refused")["accepted"], true);
    assert!(!said(waits).contains("allow"));
    assert_eq!(noted(), 2);

    computer.acts(&json!({ "Revoke": PHONE }));
    computer.until("the phone off the list", |computer| computer.phones.list().is_ok_and(|all| all.is_empty()));
    computer.closes();
}

fn copy_folder(from: &std::path::Path, to: &std::path::Path) {
    for entry in std::fs::read_dir(from).expect("a folder") {
        let entry = entry.expect("an entry");
        let there = to.join(entry.file_name());
        if entry.path().is_dir() {
            std::fs::create_dir(&there).expect("a folder");
            copy_folder(&entry.path(), &there);
        } else {
            std::fs::copy(entry.path(), there).expect("copied");
        }
    }
}
