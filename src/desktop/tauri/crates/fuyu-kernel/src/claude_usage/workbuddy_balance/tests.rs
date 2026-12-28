use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::Instant,
};

use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine as _,
};
use ring::hmac;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

use super::*;

const TICKET: &str = "ticket-that-must-stay-inside";
const SHORT: Duration = Duration::from_millis(400);
const LONG: Duration = Duration::from_secs(10);
const SUMMARY_PATH: &str = "/billing/meter/get-user-resource-summary";
const ENTERPRISE_PATH: &str = "/v2/billing/meter/get-enterprise-user-usage";

static TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn run<F: std::future::Future>(test: F) -> F::Output {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(test)
}

#[derive(Clone)]
enum Act {
    Answer { summary: (u16, String), enterprise: (u16, String) },
    WrongProof,
    OtherProtocol,
    Garbage,
    Oversized,
    Silent,
    SignedOut,
    LosesSession,
}

fn answers(summary: Value) -> Act {
    Act::Answer { summary: (200, summary.to_string()), enterprise: (500, String::new()) }
}

fn personal() -> Value {
    json!({ "code": 0, "msg": "OK", "requestId": "request-7788", "data": {
        "Uin": "100012345678",
        "SubscriptionPackageName": "Pro",
        "Packages": [
            { "PackageId": "order-445566", "CycleTotalCapacity": "1000", "CycleRemainCapacity": "500", "CapacityUnit": "credits" },
            { "PackageId": "order-778899", "CycleTotalCapacity": "3000.5", "CycleRemainCapacity": "2894.28", "CapacityUnit": "credits" },
            { "PackageId": "order-000001", "CycleTotalCapacity": "80", "CycleRemainCapacity": "80", "CapacityUnit": "GB" },
            { "PackageId": "order-000002", "CycleTotalCapacity": "0", "CycleRemainCapacity": "-3", "CapacityUnit": "credits" },
        ],
        "CreditGroups": [
            { "Kind": "plan_base", "CycleTotalCapacity": "1000", "CycleRemainCapacity": "500" },
            { "Kind": "benefit", "CycleTotalCapacity": "3000.5", "CycleRemainCapacity": "2894.28" },
        ],
    } })
}

fn nothing_personal() -> Value {
    json!({ "code": 0, "data": { "Packages": [], "CreditGroups": [] } })
}

fn company(data: Value) -> Act {
    Act::Answer { summary: (200, nothing_personal().to_string()), enterprise: (200, json!({ "code": 0, "data": data }).to_string()) }
}

#[derive(Default)]
struct Seen {
    connections: AtomicUsize,
    closed: AtomicUsize,
    frames: Mutex<Vec<Value>>,
}

struct Fake {
    root: PathBuf,
    seen: Arc<Seen>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.task.abort();
        let _ = self.root.parent().map(fs::remove_dir_all);
    }
}

async fn read(root: &Path, limit: Duration) -> Result<Reading, Fail> {
    wbipc::read(root, limit, &mut Trace::default()).await
}

fn closed() -> bool {
    false
}

fn open() -> bool {
    true
}

fn fresh_name() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst))
}

fn write_discovery(root: &Path, value: &Value) {
    fs::create_dir_all(root.join("wbipc")).unwrap();
    fs::write(root.join("wbipc").join("endpoint.json"), value.to_string()).unwrap();
}

fn root_folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("fwb-{name}")).join(".workbuddy")
}

impl Fake {
    fn start(act: Act) -> Self {
        let name = fresh_name();
        let root = root_folder(&name);
        fs::create_dir_all(&root).unwrap();
        let seen = Arc::new(Seen::default());
        let (endpoint, task) = listen(&name, &root, act, seen.clone());
        write_discovery(&root, &json!({ "endpoint": endpoint, "ticket": TICKET }));
        Self { root, seen, task }
    }

    fn connections(&self) -> usize {
        self.seen.connections.load(Ordering::SeqCst)
    }

    fn frames(&self) -> Vec<Value> {
        self.seen.frames.lock().unwrap().clone()
    }

    fn paths(&self) -> Vec<String> {
        self.frames().iter().filter_map(|frame| frame["params"]["path"].as_str().map(str::to_string)).collect()
    }

    async fn read(&self, limit: Duration) -> Result<Reading, Fail> {
        read(&self.root, limit).await
    }

    async fn trace(&self, limit: Duration) -> String {
        let mut trace = Trace::default();
        let _ = wbipc::read(&self.root, limit, &mut trace).await;
        trace.to_string()
    }

    async fn heard(&self, kind: &str) {
        let since = Instant::now();
        while !self.frames().iter().any(|frame| frame["type"] == kind) {
            assert!(since.elapsed() < LONG, "never heard {kind}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

#[cfg(windows)]
fn listen(name: &str, _root: &Path, act: Act, seen: Arc<Seen>) -> (String, tokio::task::JoinHandle<()>) {
    use tokio::net::windows::named_pipe::ServerOptions;
    let endpoint = format!(r"\\.\pipe\wbipc-fuyu-test-{name}");
    let mut waiting = ServerOptions::new().first_pipe_instance(true).create(&endpoint).unwrap();
    let address = endpoint.clone();
    let task = tokio::spawn(async move {
        loop {
            waiting.connect().await.unwrap();
            let stream = std::mem::replace(&mut waiting, ServerOptions::new().create(&address).unwrap());
            serve(stream, &address, &act, &seen).await;
        }
    });
    (endpoint, task)
}

#[cfg(target_os = "macos")]
fn listen(_name: &str, root: &Path, act: Act, seen: Arc<Seen>) -> (String, tokio::task::JoinHandle<()>) {
    let path = root.join("s");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let endpoint = path.to_string_lossy().into_owned();
    let address = endpoint.clone();
    let task = tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            serve(stream, &address, &act, &seen).await;
        }
    });
    (endpoint, task)
}

async fn serve<S: AsyncRead + AsyncWrite + Unpin>(stream: S, endpoint: &str, act: &Act, seen: &Seen) {
    seen.connections.fetch_add(1, Ordering::SeqCst);
    let _ = converse(BufReader::new(stream), endpoint, act, seen).await;
    seen.closed.fetch_add(1, Ordering::SeqCst);
}

async fn hear<S: AsyncRead + Unpin>(stream: &mut BufReader<S>, seen: &Seen) -> Option<Value> {
    let mut line = String::new();
    if stream.read_line(&mut line).await.ok()? == 0 {
        return None;
    }
    let frame: Value = serde_json::from_str(&line).unwrap();
    seen.frames.lock().unwrap().push(frame.clone());
    Some(frame)
}

async fn say<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut BufReader<S>, text: &str) -> Option<()> {
    stream.get_mut().write_all(text.as_bytes()).await.ok()?;
    stream.get_mut().write_all(b"\n").await.ok()?;
    stream.get_mut().flush().await.ok()
}

fn proof(role: &str, endpoint: &str, client: &str, server: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, TICKET.as_bytes());
    URL_SAFE_NO_PAD.encode(hmac::sign(&key, &wbipc::proof_message(role, endpoint, client, server)).as_ref())
}

async fn converse<S: AsyncRead + AsyncWrite + Unpin>(mut stream: BufReader<S>, endpoint: &str, act: &Act, seen: &Seen) -> Option<()> {
    let hello = hear(&mut stream, seen).await?;
    let client = hello["client_nonce"].as_str()?.to_string();
    match act {
        Act::Garbage => say(&mut stream, "hello, this is not the protocol").await?,
        Act::Oversized => say(&mut stream, &"x".repeat(2 * 1024 * 1024)).await?,
        Act::Silent => {}
        _ => {
            let stated = if matches!(act, Act::WrongProof) { proof("wbipc-c", endpoint, &client, "nonce-of-server") } else { proof("wbipc-s", endpoint, &client, "nonce-of-server") };
            let protocol = if matches!(act, Act::OtherProtocol) { 2 } else { 1 };
            say(&mut stream, &json!({ "type": "session_challenge", "protocol": protocol, "server_nonce": "nonce-of-server", "server_proof": stated }).to_string()).await?;
        }
    }
    let prove = hear(&mut stream, seen).await?;
    assert_eq!(prove["client_proof"], proof("wbipc-c", endpoint, &client, "nonce-of-server"));
    say(&mut stream, &json!({ "type": "session_hello_ack", "protocol": 1 }).to_string()).await?;
    let pipe = hear(&mut stream, seen).await?;
    let methods = if matches!(act, Act::SignedOut) { json!(["ping"]) } else { json!(["ping", "http.fetch"]) };
    say(&mut stream, &json!({ "jsonrpc": "2.0", "method": "broker/notice", "params": {} }).to_string()).await?;
    say(&mut stream, &json!({ "jsonrpc": "2.0", "id": pipe["id"], "result": { "channel": "ch-1", "methods": methods } }).to_string()).await?;
    while let Some(request) = hear(&mut stream, seen).await {
        let answer = match act {
            Act::LosesSession => json!({ "jsonrpc": "2.0", "id": request["id"], "error": { "code": "E_NOT_CONNECTED", "message": TICKET } }),
            Act::Answer { summary, enterprise } => {
                let (status, body) = if request["params"]["path"] == SUMMARY_PATH { summary } else { enterprise };
                json!({ "jsonrpc": "2.0", "id": request["id"], "result": { "status": status, "body_b64": STANDARD.encode(body) } })
            }
            _ => return None,
        };
        say(&mut stream, &answer.to_string()).await?;
    }
    Some(())
}

#[test]
fn proves_itself_the_way_the_published_clients_do() {
    let key = hmac::Key::new(hmac::HMAC_SHA256, b"fixture-ticket");
    let tag = hmac::sign(&key, &wbipc::proof_message("wbipc-s", r"\\.\pipe\wbipc-fixture", "client", "server"));
    assert_eq!(URL_SAFE_NO_PAD.encode(tag.as_ref()), "EN1e6Tp7mHLrbydUy88_Dl1tFWgae9rOZAUn5auk86Y");
}

#[test]
fn reads_the_credits_left_and_drops_everything_else() {
    run(async {
        let fake = Fake::start(answers(personal()));
        let reading = fake.read(LONG).await.unwrap();
        assert_eq!(reading.remaining, Some(3394.28));
        assert_eq!(reading.total, Some(4000.5));
        assert_eq!(reading.plan.as_deref(), Some("Pro"));
        let parts = reading.parts.unwrap();
        assert_eq!((parts.base, parts.reward, parts.gift, parts.purchased), (500.0, 2894.28, 0.0, 0.0));
        assert_eq!(fake.paths(), [SUMMARY_PATH]);
        let sent = json!(fake.frames()).to_string();
        assert!(!sent.contains(TICKET));
    });
}

#[test]
fn sends_no_proof_to_a_program_that_cannot_prove_itself() {
    run(async {
        for (act, expected) in [(Act::WrongProof, Fail::Untrusted), (Act::OtherProtocol, Fail::Unrecognized), (Act::Garbage, Fail::Unrecognized), (Act::Oversized, Fail::Unrecognized)] {
            let fake = Fake::start(act);
            assert_eq!(fake.read(LONG).await, Err(expected));
            assert_eq!(fake.frames().len(), 1);
            assert_eq!(fake.frames()[0]["type"], "session_hello");
        }
    });
}

#[test]
fn says_nothing_to_a_program_of_another_user() {
    run(async {
        let fake = Fake::start(answers(personal()));
        let mut trace = Trace::default();
        assert_eq!(wbipc::read_from(&fake.root, LONG, |_| false, &mut trace).await, Err(Fail::Untrusted));
        assert_eq!(trace.to_string(), "step=peer cause=-");
        assert!(fake.frames().is_empty());
    });
}

#[test]
fn gives_up_on_a_program_that_never_answers() {
    run(async {
        let fake = Fake::start(Act::Silent);
        let since = Instant::now();
        assert_eq!(fake.read(SHORT).await, Err(Fail::Failed));
        assert!(since.elapsed() < LONG);
    });
}

#[test]
fn tells_signed_out_and_rate_limited_apart() {
    run(async {
        let refused = |status| Act::Answer { summary: (status, String::new()), enterprise: (200, String::new()) };
        for (act, expected) in [
            (Act::SignedOut, Fail::SignedOut),
            (Act::LosesSession, Fail::SignedOut),
            (refused(401), Fail::SignedOut),
            (refused(403), Fail::SignedOut),
            (refused(429), Fail::RateLimited),
            (refused(502), Fail::Failed),
        ] {
            let fake = Fake::start(act);
            assert_eq!(fake.read(LONG).await, Err(expected));
            assert!(!fake.paths().contains(&ENTERPRISE_PATH.to_string()));
        }
    });
}

#[test]
fn never_turns_an_unknown_answer_into_zero() {
    run(async {
        let missing = json!({ "code": 0, "data": { "Packages": [{ "CycleTotalCapacity": "10", "CapacityUnit": "credits" }] } });
        for (body, expected) in [
            (json!({ "code": 0, "data": { "packages": [] } }), Fail::Unrecognized),
            (json!({ "code": 0, "data": null }), Fail::Unrecognized),
            (json!({ "credits": 5 }), Fail::Unrecognized),
            (json!("text"), Fail::Unrecognized),
            (missing, Fail::Unrecognized),
            (json!({ "code": 10001, "data": null }), Fail::Failed),
        ] {
            assert_eq!(Fake::start(answers(body)).read(LONG).await, Err(expected));
        }
    });
}

#[test]
fn reads_company_accounts_with_and_without_a_limit() {
    run(async {
        let limited = Fake::start(company(json!({ "limitNum": 2000, "credit": 350.5 })));
        let reading = limited.read(LONG).await.unwrap();
        assert_eq!((reading.remaining, reading.total, reading.used, reading.unlimited), (Some(1649.5), Some(2000.0), Some(350.5), false));
        assert_eq!(limited.paths(), [SUMMARY_PATH, ENTERPRISE_PATH]);

        let unlimited = Fake::start(company(json!({ "limit_num": -1, "used_num": 12 }))).read(LONG).await.unwrap();
        assert_eq!((unlimited.remaining, unlimited.total, unlimited.unlimited), (None, None, true));

        assert_eq!(Fake::start(company(json!({ "limitNum": 0, "credit": 0 }))).read(LONG).await, Err(Fail::Unreported));
        assert_eq!(Fake::start(answers(nothing_personal())).read(LONG).await, Err(Fail::Unreported));
    });
}

#[test]
fn refuses_an_address_that_is_not_a_local_workbuddy_pipe() {
    run(async {
        let root = root_folder(&fresh_name());
        fs::create_dir_all(&root).unwrap();
        assert_eq!(read(&root, SHORT).await, Err(Fail::NotRunning));
        for endpoint in [r"\\server\pipe\wbipc-1", r"\\.\pipe\other-1", r"\\.\pipe\wbipc-", r"\\.\pipe\wbipc-a\..\b", "127.0.0.1:80", "wbipc/socket"] {
            assert!(!wbipc::is_local_endpoint(endpoint));
            write_discovery(&root, &json!({ "endpoint": endpoint, "ticket": TICKET }));
            assert_eq!(read(&root, SHORT).await, Err(Fail::Untrusted));
        }
        #[cfg(windows)]
        {
            write_discovery(&root, &json!({ "endpoint": r"\\.\pipe\wbipc-fuyu-test-nobody", "ticket": TICKET }));
            assert_eq!(read(&root, SHORT).await, Err(Fail::NotRunning));
        }
        write_discovery(&root, &json!({ "endpoint": 5 }));
        assert_eq!(read(&root, SHORT).await, Err(Fail::Unrecognized));
        fs::write(root.join("wbipc").join("endpoint.json"), "x".repeat(20 * 1024)).unwrap();
        assert_eq!(read(&root, SHORT).await, Err(Fail::Unrecognized));
        let _ = root.parent().map(fs::remove_dir_all);
    });
}

#[test]
fn an_open_app_without_its_endpoint_file_is_not_called_closed() {
    run(async {
        let _turn = TESTS.lock().await;
        let root = root_folder(&fresh_name());
        fs::create_dir_all(&root).unwrap();
        for (app_running, expected) in [(closed as fn() -> bool, BalanceState::NotRunning), (open, BalanceState::NotConnected)] {
            memory().forget();
            let shown = ask_with(&root, false, SHORT, || true, app_running, None).await.unwrap();
            assert_eq!((shown.state, shown.remaining), (expected, None));
            let (gap, failures) = {
                let memory = memory();
                (memory.gap(false), memory.failures)
            };
            assert_eq!((gap, failures), (SHORT_GAP_MS, 0));
        }
        write_discovery(&root, &json!({ "endpoint": 5 }));
        assert_eq!(look(&root, SHORT, open).await.0, Err(Fail::Unrecognized));
        memory().forget();
        let _ = root.parent().map(fs::remove_dir_all);
    });
}

fn data_home() -> PathBuf {
    let home = std::env::temp_dir().join(format!("fuyu-workbuddy-home-{}", fresh_name()));
    fs::create_dir_all(&home).unwrap();
    home
}

#[test]
fn the_last_number_is_there_after_a_restart_and_survives_a_first_failure() {
    run(async {
        let _turn = TESTS.lock().await;
        let home = data_home();
        let file = home.join(crate::home_dir::CREDITS_FILE);
        memory().forget();
        let fake = Fake::start(answers(personal()));
        let first = ask_with(&fake.root, false, LONG, || true, open, Some(&home)).await.unwrap();
        assert_eq!((first.state, first.remaining), (BalanceState::Ready, Some(3394.28)));
        let text = fs::read_to_string(&file).unwrap();
        let written: Value = serde_json::from_str(&text).unwrap();
        let mut keys: Vec<&str> = written.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["readAt", "remaining", "total", "unlimited", "used"]);
        assert!(!text.contains(TICKET) && !text.contains("Pro"));

        memory().forget();
        let kept = cached_with(|| true, Some(&home)).unwrap();
        assert_eq!((kept.state, kept.remaining, kept.total, kept.updated_at), (BalanceState::Saved, Some(3394.28), Some(4000.5), first.updated_at));
        assert_eq!((kept.plan, kept.parts), (None, None));
        assert!(!memory().rests(super::super::workbuddy::now_ms(), false));

        memory().forget();
        let empty = root_folder(&fresh_name());
        fs::create_dir_all(&empty).unwrap();
        let failed = ask_with(&empty, false, SHORT, || true, open, Some(&home)).await.unwrap();
        assert_eq!((failed.state, failed.remaining, failed.updated_at), (BalanceState::NotConnected, Some(3394.28), first.updated_at));
        assert!(file.exists());
        assert!(crate::home_dir::credits_log::latest(&home).unwrap().contains("state=not-connected step=endpoint-file cause=NotFound"));

        memory().forget();
        let _ = empty.parent().map(fs::remove_dir_all);
        fs::remove_dir_all(&home).unwrap();
    });
}

#[test]
fn the_saved_number_goes_when_it_should_not_be_kept() {
    run(async {
        let _turn = TESTS.lock().await;
        let home = data_home();
        let file = home.join(crate::home_dir::CREDITS_FILE);
        let now = super::super::workbuddy::now_ms();
        let reading = Reading { remaining: Some(5.0), ..Reading::default() };

        saved::save(&home, now, &reading);
        memory().forget();
        assert_eq!(cached_with(|| false, Some(&home)), None);
        assert!(file.exists(), "a switch that was not read yet is not a reason to delete");
        configure_in(json!({}).as_object().unwrap(), Some(&home));
        assert!(file.exists());
        configure_in(json!({ "workbuddyBalance": false }).as_object().unwrap(), Some(&home));
        assert!(!file.exists());

        saved::save(&home, now, &reading);
        let fake = Fake::start(Act::SignedOut);
        let signed_out = ask_with(&fake.root, false, LONG, || true, open, Some(&home)).await.unwrap();
        assert_eq!((signed_out.state, signed_out.remaining), (BalanceState::SignedOut, None));
        assert!(!file.exists());

        for read_at in [now - MAX_READING_AGE_MS - 1, now + 60 * 60_000] {
            saved::save(&home, read_at, &reading);
            assert_eq!(saved::load(&home, now), None);
            assert!(!file.exists());
        }
        for damaged in ["{", "{\"remaining\":-3,\"readAt\":1}", "{\"readAt\":1}"] {
            fs::write(&file, damaged.replace("\"readAt\":1", &format!("\"readAt\":{now}"))).unwrap();
            assert_eq!(saved::load(&home, now), None, "{damaged}");
            assert!(!file.exists());
        }

        let mut memory = Memory::new();
        saved::save(&home, now, &reading);
        memory.recall(Some(&home), now);
        assert_eq!(memory.shown(now).unwrap().remaining, Some(5.0));
        memory.recall(Some(&home), now + MAX_READING_AGE_MS + 1);
        assert!(memory.shown(now).is_none() && !file.exists());
        fs::remove_dir_all(&home).unwrap();
    });
}

#[test]
fn a_failure_says_which_step_it_stopped_at_and_nothing_secret() {
    run(async {
        let refused = |status| Act::Answer { summary: (status, String::new()), enterprise: (500, String::new()) };
        for (act, limit, expected) in [
            (Act::WrongProof, LONG, "step=handshake cause=-"),
            (Act::Silent, SHORT, "step=handshake cause=timeout"),
            (Act::SignedOut, LONG, "step=channel cause=-"),
            (Act::LosesSession, LONG, "step=summary cause=refused-E_NOT_CONNECTED"),
            (refused(502), LONG, "step=summary cause=http-502"),
            (answers(nothing_personal()), LONG, "step=enterprise-usage cause=http-500"),
        ] {
            assert_eq!(Fake::start(act).trace(limit).await, expected);
        }
        let root = root_folder(&fresh_name());
        fs::create_dir_all(&root).unwrap();
        let mut trace = Trace::default();
        assert_eq!(wbipc::read(&root, SHORT, &mut trace).await, Err(Fail::NotRunning));
        assert!(trace.to_string().starts_with("step=endpoint-file cause=NotFound"), "{trace}");
        let _ = root.parent().map(fs::remove_dir_all);

        trace.refusal(Some("ticket-that-must-stay-inside"));
        assert_eq!(trace.to_string(), "step=endpoint-file cause=refused");
        assert_eq!(trace::line("t", "0.4.5", BalanceState::NotConnected, &trace), "t v0.4.5 state=not-connected step=endpoint-file cause=refused\n");
        assert_eq!(trace::line("t", "0.4.5", BalanceState::Ready, &trace), "t v0.4.5 state=ready\n");
    });
}

#[test]
fn only_a_change_is_worth_a_line_in_the_log() {
    let mut memory = Memory::new();
    let mut trace = Trace::default();
    assert_eq!(memory.changed(&trace), None);
    memory.settle(Err(Fail::NotConnected), 1);
    assert_eq!(memory.changed(&trace), Some(BalanceState::NotConnected));
    assert_eq!(memory.changed(&trace), None);
    trace.enter(trace::Step::Pipe);
    assert_eq!(memory.changed(&trace), Some(BalanceState::NotConnected));
    memory.settle(Ok(Reading::default()), 2);
    assert_eq!(memory.changed(&trace), Some(BalanceState::Ready));
    trace.enter(trace::Step::Summary);
    assert_eq!(memory.changed(&trace), None);
}

#[test]
fn asks_once_for_several_readers_and_shows_no_secret() {
    run(async {
        let _turn = TESTS.lock().await;
        memory().forget();
        let fake = Fake::start(answers(personal()));
        let on = || true;
        let root = fake.root.clone();
        let other = tokio::spawn(async move { ask_with(&root, true, LONG, || true, closed, None).await });
        let first = ask_with(&fake.root, false, LONG, on, closed, None).await;
        let second = other.await.unwrap();
        assert_eq!(first, second);
        assert_eq!(ask_with(&fake.root, false, LONG, on, closed, None).await, first);
        assert_eq!(cached_with(on, None), first);
        assert_eq!(fake.connections(), 1);
        let shown = serde_json::to_string(&first).unwrap();
        for hidden in [TICKET, "wbipc", "order-", "100012345678", "request-7788"] {
            assert!(!shown.contains(hidden) && !format!("{first:?}").contains(hidden));
        }
        assert_eq!(serde_json::to_value(&first).unwrap()["state"], "ready");
        memory().forget();
    });
}

#[test]
fn reading_the_cache_never_connects() {
    run(async {
        let _turn = TESTS.lock().await;
        memory().forget();
        let fake = Fake::start(answers(personal()));
        assert_eq!(cached_with(|| true, None), None);
        assert_eq!(ask_with(&fake.root, true, LONG, || false, closed, None).await, None);
        assert_eq!(fake.connections(), 0);
    });
}

#[test]
fn switching_off_hangs_up_at_once_and_forgets() {
    run(async {
        let _turn = TESTS.lock().await;
        memory().forget();
        let fake = Fake::start(Act::Silent);
        let allowed = Arc::new(AtomicBool::new(true));
        let (root, switch) = (fake.root.clone(), allowed.clone());
        let asking = tokio::spawn(async move { ask_with(&root, false, Duration::from_secs(60), move || switch.load(Ordering::SeqCst), closed, None).await });
        fake.heard("session_hello").await;
        let since = Instant::now();
        configure(json!({ "workbuddyBalance": false }).as_object().unwrap());
        assert_eq!(asking.await.unwrap(), None);
        while fake.seen.closed.load(Ordering::SeqCst) == 0 {
            assert!(since.elapsed() < LONG);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(memory().state.is_none() && memory().running.is_none());

        memory().settle(Ok(Reading { remaining: Some(5.0), ..Reading::default() }), 1);
        configure(json!({}).as_object().unwrap());
        assert!(memory().reading.is_some());
        configure(json!({ "workbuddyBalance": false }).as_object().unwrap());
        assert!(memory().reading.is_none());
    });
}

#[test]
fn the_switch_is_on_until_the_user_turns_it_off() {
    assert!(allowed_by(json!({}).as_object().unwrap()));
    assert!(allowed_by(json!({ "workbuddyBalance": true }).as_object().unwrap()));
    for off in [json!(false), json!("false"), json!(0)] {
        assert!(!allowed_by(json!({ "workbuddyBalance": off }).as_object().unwrap()));
    }
}

#[test]
fn a_config_that_was_not_read_yet_does_not_count_as_switched_on() {
    let registry = crate::builtins::BuiltinRegistry::uninitialized();
    assert_eq!(registry.settled_config(crate::claude_usage::PLUGIN_ID), None);
    registry.init_from_file(None, None);
    assert!(registry.settled_config(crate::claude_usage::PLUGIN_ID).is_some());
}

#[test]
fn an_entry_that_cannot_be_read_counts_as_switched_off() {
    let id = crate::claude_usage::PLUGIN_ID;
    let dir = std::env::temp_dir().join(format!("fuyu-workbuddy-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(crate::builtins::FILE);
    let opened = |text: &str| {
        std::fs::write(&file, text).unwrap();
        let registry = crate::builtins::BuiltinRegistry::uninitialized();
        registry.init_from_file(Some(file.clone()), None);
        registry
    };
    let on = |registry: &crate::builtins::BuiltinRegistry| registry.settled_config(id).is_some_and(|config| allowed_by(&config));
    let damaged = format!("- id: {id}\n  disabled: false\n  config: {{workbuddyBalance: false\n");

    let registry = opened(&damaged);
    assert!(registry.is_enabled(id));
    assert!(!on(&registry));
    assert_eq!(Value::Object(registry.config(id)), json!({ "workbuddyBalance": false }));

    let backup = dir.join(crate::builtins::recovery::SWITCHES_FILE);
    let saved = |config: Value| std::fs::write(&backup, json!({ "version": 1, "plugins": { id: { "enabled": true, "config": config } } }).to_string()).unwrap();
    saved(json!({}));
    assert!(!on(&opened(&damaged)));
    saved(json!({ "workbuddyBalance": false }));
    assert!(!on(&opened(&damaged)));
    std::fs::remove_file(&backup).unwrap();
    assert!(on(&opened(&format!("- id: {id}\n"))));

    for unread in ["config: {workbuddyBalance: false}", "config:\n      workbuddyBalance: false", "config:\n    workbuddyBalance:"] {
        saved(json!({}));
        let registry = opened(&format!("- id: {id}\n  {unread}\n"));
        assert!(!on(&registry), "{unread}");
    }
    let inline = opened(&format!("- id: {id}\n  config: {{workbuddyBalance: false}}\n"));
    assert!(inline.configure(id, "workbuddyBalance", None).is_err());
    assert!(!on(&inline));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stays_off_when_an_older_plugins_file_comes_back() {
    let id = crate::claude_usage::PLUGIN_ID;
    let dir = std::env::temp_dir().join(format!("fuyu-workbuddy-restored-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(crate::builtins::FILE);
    let older = format!("- id: {id}\n  config:\n    codex: true\n");
    let open = || {
        let registry = crate::builtins::BuiltinRegistry::uninitialized();
        registry.init_from_file(Some(file.clone()), None);
        registry
    };
    let on = |registry: &crate::builtins::BuiltinRegistry| registry.settled_config(id).is_some_and(|config| allowed_by(&config));
    let reread = |registry: &crate::builtins::BuiltinRegistry, text: &str| {
        std::fs::write(&file, text).unwrap();
        assert!(!registry.follow(text, crate::builtins::recovery::read(text)).stale);
    };
    std::fs::write(&file, &older).unwrap();
    let registry = open();
    assert!(on(&registry));
    registry.configure(id, "workbuddyBalance", Some(json!(false))).unwrap();
    reread(&registry, &older);
    assert!(!on(&registry));
    assert_eq!(registry.config(id)["codex"], json!(true));

    let registry = open();
    assert!(!on(&registry));
    reread(&registry, &older);
    assert!(!on(&registry));
    registry.configure(id, "workbuddyBalance", None).unwrap();
    assert!(on(&registry));
    reread(&registry, &older);
    assert!(on(&registry) && on(&open()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn waits_longer_after_each_failure_and_keeps_the_last_number() {
    const MINUTE: i64 = 60_000;
    let mut memory = Memory::new();
    let at = 1_800_000_000_000_i64;
    assert!(!memory.rests(at, false));
    memory.settle(Ok(Reading { remaining: Some(5.0), ..Reading::default() }), at);
    assert!(memory.rests(at + 5 * MINUTE - 1, false) && !memory.rests(at + 5 * MINUTE, false));
    assert!(memory.rests(at + MINUTE - 1, true) && !memory.rests(at + MINUTE, true));

    let mut waits = Vec::new();
    for _ in 0..7 {
        memory.settle(Err(Fail::RateLimited), at);
        assert_eq!(memory.gap(true), memory.gap(false));
        waits.push(memory.gap(false) / MINUTE);
    }
    assert_eq!(waits, [5, 10, 20, 40, 60, 60, 60]);
    let shown = memory.shown(at + MINUTE).unwrap();
    assert_eq!((shown.state, shown.remaining, shown.updated_at), (BalanceState::RateLimited, Some(5.0), Some(at)));
    assert_eq!(memory.shown(at + 25 * 60 * MINUTE).unwrap().remaining, None);

    memory.settle(Err(Fail::NotRunning), at);
    assert_eq!((memory.gap(false), memory.failures), (MINUTE, 0));
    assert_eq!(memory.shown(at).unwrap().remaining, Some(5.0));
    memory.settle(Err(Fail::RateLimited), at);
    for _ in 0..3 {
        memory.settle(Err(Fail::SignedOut), at);
        assert_eq!((memory.gap(false), memory.failures), (MINUTE, 0));
    }
    assert_eq!(memory.shown(at).unwrap().remaining, None);
}
