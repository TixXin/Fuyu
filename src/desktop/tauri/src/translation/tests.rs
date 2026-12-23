use fuyu_kernel::translation::ask::{conversation, readiness_with, Readiness};
use fuyu_kernel::translation::engines::EngineSecret;
use fuyu_kernel::runtime::DefaultHooks;
use super::ask::ai_status;
use super::{
    parse_translation_custom_address, parse_translation_shortcuts, parse_translation_target_is_island,
    read_for_panel, should_open_in_island,
};
use fuyu_kernel::translation::provider::{completions_url, find_provider};
use fuyu_kernel::translation::request::{instruction_and_text, normalize_reasoning_effort, request, resolve_secret, Target, Translated, Wait};
use fuyu_kernel::translation::saved_settings::{self, DefaultEngine, SavedSettings};
use fuyu_kernel::translation::stops::{stop, stoppable};
use super::{
    address::{self, save_translation_custom_address}, delete_translation_secret, engines, engines_with,
    has_translation_secret, parse_optional_shortcut, save_translation_secret, secret_store,
    TranslatorEngines, WantedBinding, DEFAULT_SELECTION_SHORTCUT, DEFAULT_SHORTCUT,
};
use crate::user_error::UserError;
use plugin_base::{Rpc, Serve, ServiceFailure};
use reqwest::Url;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

const SECRET: &str = "sk-fuyu-test-0123456789abcdef";

fn engine(status: &str, kind: &str, body: &str) -> (Url, mpsc::Receiver<String>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let reply = format!("HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
    let (sender, received) = mpsc::channel();
    thread::spawn(move || {
        let Ok((stream, _)) = listener.accept() else { return };
        let mut reader = BufReader::new(stream);
        let mut seen = String::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap_or(0);
            }
            seen.push_str(&line);
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; length];
        let _ = reader.read_exact(&mut body);
        seen.push_str(&String::from_utf8_lossy(&body));
        let _ = reader.get_mut().write_all(reply.as_bytes());
        let _ = sender.send(seen);
    });
    (Url::parse(&format!("http://{address}/chat/completions")).unwrap(), received)
}

fn custom_target(endpoint: Url, secret: Option<&str>) -> Target {
    Target { provider: find_provider(Some("custom")).unwrap(), endpoint, model: "test-model".into(), secret: secret.map(str::to_owned), reasoning_effort: None }
}

fn ask(endpoint: Url, pieces: Option<&(dyn Fn(String) -> bool + Send + Sync)>) -> Result<Translated, UserError> {
    tauri::async_runtime::block_on(request(&DefaultHooks, &custom_target(endpoint, Some(SECRET)), instruction_and_text("Translate.", "hello"), Wait::Whole, pieces))
}

fn ask_without_secret(endpoint: Url) -> Result<Translated, UserError> {
    tauri::async_runtime::block_on(request(&DefaultHooks, &custom_target(endpoint, None), instruction_and_text("Translate.", "hello"), Wait::Whole, None))
}

fn only_in_the_header(request: &str) {
    let lines: Vec<&str> = request.lines().filter(|line| line.contains(SECRET)).collect();
    assert_eq!(lines.len(), 1, "{request}");
    assert!(lines[0].to_ascii_lowercase().starts_with("authorization: bearer "), "{request}");
}

fn shown_to_the_host(error: UserError) -> String {
    let error = error.into_serve_error();
    format!("{} {} {}", error.code, error.message, error.data.map(|data| data.to_string()).unwrap_or_default())
}

#[test]
fn the_secret_goes_to_the_engine_only_as_the_bearer_header() {
    let (endpoint, seen) = engine("200 OK", "application/json", r#"{"choices":[{"message":{"content":"你好"},"finish_reason":"stop"}]}"#);
    let translated = ask(endpoint, None).unwrap();
    assert_eq!(translated, Translated { text: "你好".into(), engine: "custom" });
    assert!(!serde_json::to_string(&translated).unwrap().contains(SECRET));
    only_in_the_header(&seen.recv().unwrap());
}

#[test]
fn streamed_pieces_and_the_result_never_carry_the_secret() {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"好\"}}]}\n\ndata: [DONE]\n\n";
    let (endpoint, seen) = engine("200 OK", "text/event-stream", body);
    let pieces = Mutex::new(Vec::new());
    let keep = |piece: String| {
        pieces.lock().unwrap().push(piece);
        true
    };
    let translated = ask(endpoint, Some(&keep)).unwrap();
    assert_eq!(translated.text, "你好");
    assert_eq!(*pieces.lock().unwrap(), ["你", "好"]);
    assert!(!format!("{:?}{}", pieces.lock().unwrap(), serde_json::to_string(&translated).unwrap()).contains(SECRET));
    only_in_the_header(&seen.recv().unwrap());
}

#[test]
fn a_stream_stops_reading_once_the_caller_stops_wanting_pieces() {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"一\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"二\"}}]}\n\ndata: [DONE]\n\n";
    let (endpoint, _seen) = engine("200 OK", "text/event-stream", body);
    let pieces = Mutex::new(Vec::new());
    let first_only = |piece: String| {
        pieces.lock().unwrap().push(piece);
        false
    };
    assert_eq!(ask(endpoint, Some(&first_only)).unwrap().text, "一");
    assert_eq!(*pieces.lock().unwrap(), ["一"]);
}

fn paced_engine(head: &str, parts: Vec<(Duration, String)>) -> Url {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let head = head.to_owned();
    thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else { return };
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut length = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
        let _ = reader.read_exact(&mut vec![0; length]);
        for (wait, part) in std::iter::once((Duration::ZERO, head)).chain(parts) {
            thread::sleep(wait);
            if stream.write_all(part.as_bytes()).and_then(|()| stream.flush()).is_err() {
                return;
            }
        }
    });
    Url::parse(&format!("http://{address}/chat/completions")).unwrap()
}

const BROKEN_OFF_STREAM: &str = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: 100000\r\nconnection: close\r\n\r\n";

#[test]
fn a_connection_that_breaks_after_the_last_piece_keeps_the_whole_answer() {
    let piece = "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\n\n".to_owned();
    let stop = "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n".to_owned();
    let whole = paced_engine(BROKEN_OFF_STREAM, vec![(Duration::ZERO, piece.clone()), (Duration::ZERO, stop)]);
    assert_eq!(ask(whole, Some(&|_| true)).unwrap().text, "你好");
    let half = paced_engine(BROKEN_OFF_STREAM, vec![(Duration::ZERO, piece)]);
    assert_eq!(ask(half, Some(&|_| true)).unwrap_err().code(), "net.interrupted");
}

#[test]
fn a_refusal_says_what_kind_it_is_and_why_even_inside_a_successful_answer() {
    let refused = |status: &str, kind: &str, body: &str| {
        let (endpoint, _seen) = engine(status, kind, body);
        let shown = ask(endpoint, Some(&|_| true)).unwrap_err().into_serve_error();
        (shown.code, shown.data.unwrap()["detail"].as_str().unwrap_or_default().to_owned())
    };
    let said = |code: &str, detail: &str| (code.to_owned(), detail.to_owned());
    assert_eq!(refused("429 Too Many Requests", "application/json", r#"{"error":{"message":"slow down"}}"#), said("translation.rateLimited", "slow down"));
    assert_eq!(refused("502 Bad Gateway", "text/html", "<html>nginx</html>"), said("translation.serviceDown", ""));
    assert_eq!(refused("200 OK", "application/json", r#"{"error":{"message":"no such model"}}"#), said("translation.refused", "no such model"));
    assert_eq!(refused("200 OK", "text/event-stream", "data: {\"error\":{\"code\":429,\"message\":\"slow down\"}}\n\n"), said("translation.rateLimited", "slow down"));
    assert_eq!(refused("200 OK", "text/plain", "hello"), said("net.unreadable", "expected value at line 1 column 1"));
}

#[test]
fn a_service_that_hangs_up_without_answering_is_not_called_unreachable() {
    let silent = paced_engine("", Vec::new());
    assert_eq!(ask(silent, None).unwrap_err().code(), "net.interrupted");
}

#[test]
fn a_stopped_request_ends_at_once_and_hangs_up_on_the_service() {
    let piece = "data: {\"choices\":[{\"delta\":{\"content\":\"一\"}}]}\n\n".to_owned();
    let (hung_up, seen) = mpsc::channel();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let endpoint = Url::parse(&format!("http://{}/chat/completions", listener.local_addr().unwrap())).unwrap();
    thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else { return };
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{piece}").as_bytes());
        while !matches!(stream.read(&mut [0; 4096]), Ok(0) | Err(_)) {}
        let _ = hung_up.send(());
    });
    let stop_after_one = |_: String| {
        stop("window-closed");
        true
    };
    let work = async {
        let target = custom_target(endpoint, None);
        request(&DefaultHooks, &target, instruction_and_text("Answer.", "hello"), Wait::Conversation, Some(&stop_after_one)).await
    };
    let error = tauri::async_runtime::block_on(stoppable(Some("window-closed".into()), work)).unwrap_err();
    assert_eq!(error.code(), "ai.stopped");
    seen.recv_timeout(Duration::from_secs(5)).unwrap();
}

#[test]
fn a_slow_answer_gets_as_long_as_its_callers_wait_while_a_silent_service_is_dropped_sooner() {
    let seconds = Duration::from_secs;
    let cloud = Wait::Whole.limits(true, false);
    assert_eq!((cloud.connect, cloud.silence, cloud.total), (seconds(10), Some(seconds(30)), seconds(120)));
    assert_eq!(Wait::Whole.limits(false, false).silence, None, "an answer that comes in one piece is silent until it is done");
    assert_eq!(Wait::Whole.limits(true, true).silence, Some(seconds(120)), "a model on this computer may have to load first");
    let conversation = Wait::Conversation.limits(true, false);
    assert_eq!((conversation.silence, conversation.total), (Some(seconds(30)), seconds(300)));
}

#[test]
fn a_conversation_goes_out_whole_and_streams_back_without_the_secret() {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"三\"}}]}\n\ndata: [DONE]\n\n";
    let (endpoint, seen) = engine("200 OK", "text/event-stream", body);
    let turns = serde_json::from_value::<Vec<fuyu_kernel::translation::ask::AskMessage>>(json!([
        { "role": "user", "text": "一" },
        { "role": "assistant", "text": "二" },
        { "role": "user", "text": "看图", "images": ["data:image/png;base64,iVBORw0KGgo="] }
    ]))
    .unwrap();
    let pieces = Mutex::new(Vec::new());
    let keep = |piece: String| {
        pieces.lock().unwrap().push(piece);
        true
    };
    let answered = tauri::async_runtime::block_on(request(&DefaultHooks, &custom_target(endpoint, Some(SECRET)), conversation(&turns, None).unwrap(), Wait::Conversation, Some(&keep))).unwrap();
    assert_eq!(answered.text, "三");
    assert_eq!(*pieces.lock().unwrap(), ["三"]);
    let wire = seen.recv().unwrap();
    only_in_the_header(&wire);
    let sent: Value = serde_json::from_str(&wire[wire.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert_eq!(sent["stream"], true);
    let roles: Vec<&str> = sent["messages"].as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
    assert_eq!(sent["messages"][3]["content"][1]["image_url"]["url"], "data:image/png;base64,iVBORw0KGgo=");
    assert!(serde_json::from_value::<Vec<fuyu_kernel::translation::ask::AskMessage>>(json!([{ "role": "user", "text": "x", "secret": "y" }])).is_err());
}

#[test]
fn an_engine_error_keeps_its_code_and_args_for_the_host_but_not_the_secret() {
    let (endpoint, seen) = engine("401 Unauthorized", "application/json", &format!(r#"{{"error":"bad key {SECRET}"}}"#));
    let error = ask(endpoint, None).unwrap_err();
    assert_eq!(error.code(), "translation.keyRejected");
    assert!(!serde_json::to_string(&error).unwrap().contains(SECRET));
    let shown = error.into_serve_error();
    assert_eq!(shown.code, "translation.keyRejected");
    assert_eq!(shown.data, Some(serde_json::json!({ "args": { "service": "自定义接口", "status": 401 }, "detail": "bad key ***" })));
    assert!(!format!("{} {:?}", shown.message, shown.data).contains(SECRET));
    only_in_the_header(&seen.recv().unwrap());
}

#[test]
fn an_unreachable_engine_says_so_without_the_secret() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let endpoint = Url::parse(&format!("http://{}/chat/completions", listener.local_addr().unwrap())).unwrap();
    drop(listener);
    let error = ask(endpoint, None).unwrap_err();
    assert_eq!(error.code(), "net.unreachable");
    assert!(!shown_to_the_host(error).contains(SECRET));
}

#[test]
fn user_errors_reach_the_host_with_their_own_code_args_and_detail() {
    let plain = UserError::new("translation.empty", "Enter the text to translate.").into_serve_error();
    assert_eq!((plain.code.as_str(), plain.message.as_str(), plain.data), ("translation.empty", "Enter the text to translate.", None));
    let full = UserError::new("translation.unfinished", "DeepSeek did not finish.").arg("service", "DeepSeek").detail("content_filter").into_serve_error();
    assert_eq!(full.data, Some(serde_json::json!({ "args": { "service": "DeepSeek" }, "detail": "content_filter" })));
}

#[test]
fn engines_list_every_engine_with_only_whether_it_has_a_secret() {
    let listed = engines_with(|provider| Ok(provider.id == "deepseek"), || Ok(None)).unwrap();
    let json = serde_json::to_value(&listed).unwrap();
    let engines = json["engines"].as_array().unwrap();
    assert_eq!(engines.len(), 7);
    assert_eq!(engines[0], serde_json::json!({ "engine": "deepseek", "hasSecret": true }));
    assert!(engines.iter().all(|entry| entry.as_object().unwrap().keys().map(String::as_str).eq(["engine", "hasSecret"])));
    assert!(engines[1..].iter().all(|entry| entry["hasSecret"] == false));
    assert_eq!(engines.last().unwrap()["engine"], "custom");
    let none: TranslatorEngines = engines_with(|_| Ok(false), || Ok(Some("https://api.example.com/v1".into()))).unwrap();
    assert!(!none.engines.contains(&EngineSecret { engine: "deepseek", has_secret: true }));
    assert!(!none.engines.contains(&EngineSecret { engine: "custom", has_secret: true }));
    let local: TranslatorEngines = engines_with(|_| Ok(false), || Ok(Some("http://localhost:11434/v1".into()))).unwrap();
    assert!(local.engines.contains(&EngineSecret { engine: "custom", has_secret: true }));
    assert_eq!(engines_with(|_| Err(UserError::new("credential.read", "Could not read.")), || Ok(None)).unwrap_err().code(), "credential.read");
}

#[test]
fn loopback_custom_endpoints_work_without_a_key_and_remote_ones_still_require_it() {
    let custom = find_provider(Some("custom")).unwrap();
    let deepseek = find_provider(Some("deepseek")).unwrap();
    for raw in ["http://localhost:11434/v1", "http://127.0.0.1:8080", "http://[::1]:11434/v1"] {
        let url = completions_url(custom, Some(raw)).unwrap();
        assert_eq!(resolve_secret(custom, &url, |_| Ok(None)).unwrap(), None);
        assert_eq!(resolve_secret(custom, &url, |_| Ok(Some(format!(" {SECRET} ")))).unwrap().as_deref(), Some(SECRET));
    }
    let remote = completions_url(custom, Some("https://api.example.com/v1")).unwrap();
    assert_eq!(resolve_secret(custom, &remote, |_| Ok(None)).unwrap_err().code(), "translation.noKey");
    assert_eq!(resolve_secret(custom, &remote, |_| Ok(Some("   ".into()))).unwrap_err().code(), "translation.noKey");
    assert_eq!(resolve_secret(custom, &remote, |_| Ok(Some(SECRET.into()))).unwrap().as_deref(), Some(SECRET));
    let builtin_loopback = Url::parse("http://127.0.0.1:8080/chat/completions").unwrap();
    assert_eq!(resolve_secret(deepseek, &builtin_loopback, |_| Ok(None)).unwrap_err().code(), "translation.noKey");

    let (endpoint, seen) = engine("200 OK", "application/json", r#"{"choices":[{"message":{"content":"免密译文"},"finish_reason":"stop"}]}"#);
    let translated = ask_without_secret(endpoint).unwrap();
    assert_eq!(translated, Translated { text: "免密译文".into(), engine: "custom" });
    let wire = seen.recv().unwrap();
    assert!(!wire.to_ascii_lowercase().contains("authorization:"), "{wire}");
}

#[test]
fn empty_translation_shortcuts_turn_the_hotkey_off_without_falling_back_to_defaults() {
    assert!(parse_optional_shortcut("").unwrap().is_none());
    assert!(parse_optional_shortcut("   ").unwrap().is_none());
    assert_eq!(parse_optional_shortcut("Ctrl+Shift+F").unwrap().map(|binding| binding.label), Some("Ctrl+Shift+F".into()));
    assert_eq!(parse_optional_shortcut("F").err().unwrap().code(), "shortcut.invalid");

    assert_eq!(WantedBinding::Default.resolve(DEFAULT_SHORTCUT).map(|binding| binding.label), Some("Ctrl+Shift+F".into()));
    assert_eq!(WantedBinding::Default.resolve(DEFAULT_SELECTION_SHORTCUT).map(|binding| binding.label), Some("Ctrl+Alt+T".into()));
    let off = WantedBinding::from_option(None);
    assert!(matches!(off, WantedBinding::Off));
    assert!(off.resolve(DEFAULT_SHORTCUT).is_none());
    assert!(off.resolve(DEFAULT_SELECTION_SHORTCUT).is_none());
    let custom = parse_optional_shortcut("Ctrl+Alt+Q").unwrap();
    assert_eq!(WantedBinding::from_option(custom).resolve(DEFAULT_SHORTCUT).map(|binding| binding.label), Some("Ctrl+Alt+Q".into()));
}

#[test]
fn the_translator_methods_are_registered_for_the_host() {
    let serve = plugin_base::Serve::registered().unwrap();
    for name in [
        "translator.ask",
        "translator.askStatus",
        "translator.defaultEngine",
        "translator.engines",
        "translator.rewrite",
        "translator.translate",
    ] {
        assert!(serve.names().contains(&name), "{name} is missing from {:?}", serve.names());
    }
}

static HOST_TEST_LOCK: Mutex<()> = Mutex::new(());

struct HostTestScope {
    _guard: std::sync::MutexGuard<'static, ()>,
    home: Option<std::path::PathBuf>,
}

impl HostTestScope {
    fn new(translation_settings: Option<Value>) -> Self {
        let guard = HOST_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        secret_store::clear();
        address::save("").unwrap();
        let home = translation_settings.map(|value| {
            let unique = format!(
                "fuyu-translation-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let dir = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&dir).unwrap();
            let file = json!({
                "app": "fuyu",
                "version": 1,
                "keys": {
                    "fuyu-translation-settings": value.to_string(),
                }
            });
            std::fs::write(dir.join("settings.json"), file.to_string()).unwrap();
            dir
        });
        saved_settings::set_home(home.clone());
        Self { _guard: guard, home }
    }
}

impl Drop for HostTestScope {
    fn drop(&mut self) {
        saved_settings::set_home(None);
        secret_store::clear();
        let _ = address::save("");
        if let Some(dir) = &self.home {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

struct Host {
    to_rust: std::io::PipeWriter,
    from_rust: mpsc::Receiver<Value>,
    _rpc: Rpc,
    next_id: u64,
}

impl Host {
    fn start() -> Self {
        let mut serve = Serve::registered().unwrap();
        serve.block_on_with(|future| tauri::async_runtime::block_on(future));
        let (host_reads, rust_writes) = std::io::pipe().unwrap();
        let (rust_reads, to_rust) = std::io::pipe().unwrap();
        let rpc = Rpc::start_serving(rust_reads, rust_writes, Some(Arc::new(serve)), |_, _| {}, |_| {});
        let (sender, from_rust) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(host_reads).lines().map_while(Result::ok) {
                let _ = sender.send(serde_json::from_str(&line).unwrap());
            }
        });
        Self { to_rust, from_rust, _rpc: rpc, next_id: 1 }
    }

    fn call_raw(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        writeln!(self.to_rust, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).unwrap();
        loop {
            let message = self.from_rust.recv_timeout(Duration::from_secs(10)).unwrap();
            if message["id"] == id {
                return message;
            }
        }
    }

    fn ok(&mut self, method: &str, params: Value) -> Value {
        let message = self.call_raw(method, params);
        assert!(message.get("error").is_none(), "{method} failed: {message}");
        message["result"].clone()
    }

    fn error(&mut self, method: &str, params: Value) -> Value {
        self.call_raw(method, params)["error"].clone()
    }
}

#[test]
fn the_host_cannot_choose_where_a_secret_goes_and_custom_uses_the_saved_address() {
    let _scope = HostTestScope::new(None);
    let (endpoint, seen) = engine("200 OK", "application/json", r#"{"choices":[{"message":{"content":"hi"},"finish_reason":"stop"}]}"#);
    let mut host = Host::start();
    let address = endpoint.as_str().trim_end_matches("/chat/completions").to_string();
    let calls = [
        ("translator.translate", json!({ "text": "hello", "direction": "auto", "provider": "custom", "baseUrl": address, "model": "m" })),
        ("translator.rewrite", json!({ "text": "hello", "task": "polish", "provider": "custom", "baseUrl": address, "model": "m" })),
    ];
    address::save("").unwrap();
    for (method, params) in &calls {
        let error = host.error(method, params.clone());
        assert_eq!(error["code"], "translation.noAddress", "{method}: {error}");
        assert_eq!(error["data"], json!({ "args": { "service": "自定义接口" } }));
        assert!(!error.to_string().contains(&address) && !error.to_string().contains(SECRET), "{error}");
    }
    address::save("http://api.example.com/v1").unwrap();
    for (method, params) in &calls {
        let error = host.error(method, params.clone());
        assert_eq!(error["code"], "translation.urlScheme", "{method} should check the saved address, not the caller's: {error}");
    }
    address::save("  ").unwrap();
    assert_eq!(address::read().unwrap(), None);
    assert!(seen.recv_timeout(Duration::from_millis(300)).is_err(), "the engine at the caller's address was reached");
    let (declarations, _) = plugin_base::ts::typescript(&plugin_base::ts::described());
    let entries: Vec<&str> = declarations.lines().filter(|line| line.trim_start().starts_with("\"translator.")).collect();
    assert_eq!(entries.len(), 6, "{declarations}");
    assert!(entries.iter().all(|line| !line.contains("baseUrl")), "{entries:?}");
    assert!(declarations.contains("export type AskMessage = "), "a list parameter must declare its item type: {declarations}");
}

#[test]
fn readiness_says_whether_a_model_is_set_up_and_local_without_reaching_it() {
    let none = |_: &fuyu_kernel::translation::provider::Provider| Ok(None);
    let local = readiness_with(Some("custom"), Some("http://127.0.0.1:11434/v1"), Some("qwen3:8b"), none, || Ok(None)).unwrap();
    assert_eq!(local, Readiness { engine: "custom", ready: true, local: true });
    let remote = readiness_with(Some("custom"), Some("https://api.example.com/v1"), Some("m"), none, || Ok(None)).unwrap();
    assert_eq!(remote, Readiness { engine: "custom", ready: false, local: false });
    let keyed = readiness_with(Some("custom"), Some("https://api.example.com/v1"), Some("m"), |_| Ok(Some(SECRET.into())), || Ok(None)).unwrap();
    assert_eq!(keyed, Readiness { engine: "custom", ready: true, local: false });
    let builtin = readiness_with(Some("deepseek"), None, None, none, || Ok(None)).unwrap();
    assert_eq!(builtin, Readiness { engine: "deepseek", ready: false, local: false });
    let modelless = readiness_with(Some("siliconflow"), None, Some(" "), |_| Ok(Some(SECRET.into())), || Ok(None)).unwrap();
    assert_eq!(modelless, Readiness { engine: "siliconflow", ready: false, local: false });
    let broken = readiness_with(Some("custom"), Some("ftp://127.0.0.1/v1"), Some("m"), none, || Ok(None)).unwrap_err();
    assert_eq!(broken.code(), "translation.urlScheme");
    assert_eq!(readiness_with(Some("nope"), None, None, none, || Ok(None)).unwrap_err().code(), "translation.provider");
}

#[test]
fn only_the_custom_engine_falls_back_to_the_saved_address() {
    let custom = find_provider(Some("custom")).unwrap();
    let deepseek = find_provider(Some("deepseek")).unwrap();
    let saved = || Ok(Some("https://saved.example/v1".to_owned()));
    let nothing = || Ok(None);
    let never = || -> Result<Option<String>, UserError> { panic!("the saved address should not be read") };
    assert_eq!(fuyu_kernel::translation::address::stored_or(custom, None, saved).unwrap().as_deref(), Some("https://saved.example/v1"));
    assert_eq!(fuyu_kernel::translation::address::stored_or(custom, Some("https://window.example"), never).unwrap().as_deref(), Some("https://window.example"));
    assert_eq!(fuyu_kernel::translation::address::stored_or(deepseek, None, never).unwrap(), None);
    let missing = fuyu_kernel::translation::address::stored_or(custom, None, nothing).unwrap_err();
    assert_eq!(missing.code(), "translation.noAddress");
    assert!(!shown_to_the_host(missing).contains(SECRET));
    let failed = fuyu_kernel::translation::address::stored_or(custom, None, || Err(UserError::new("credential.read", "Could not read."))).unwrap_err();
    assert_eq!(failed.code(), "credential.read");
    assert_eq!(address::save(&format!("https://{}.example", "a".repeat(500))).unwrap_err().code(), "translation.urlLong");
}

#[test]
fn the_shortcuts_and_window_are_the_background_listed_for_translation() {
    let catalog = crate::plugin_kernel::builtins::catalog();
    let translation = catalog.iter().find(|plugin| plugin.id == super::PLUGIN_ID).expect("translation is a built-in plugin");
    let names = [super::background::SHORTCUTS.to_owned(), super::background::WINDOW.to_owned()];
    assert_eq!(translation.background.as_deref(), Some(&names[..]));
}

#[test]
fn reasoning_effort_is_omitted_by_default_and_sent_only_for_valid_levels() {
    assert_eq!(normalize_reasoning_effort(None), None);
    assert_eq!(normalize_reasoning_effort(Some("")), None);
    assert_eq!(normalize_reasoning_effort(Some("default")), None);
    assert_eq!(normalize_reasoning_effort(Some("xhigh")), None);
    assert_eq!(normalize_reasoning_effort(Some(" none ")).as_deref(), Some("none"));
    for level in ["none", "low", "medium", "high"] {
        assert_eq!(normalize_reasoning_effort(Some(level)).as_deref(), Some(level));
    }

    let (endpoint, seen) = engine("200 OK", "application/json", r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}"#);
    assert_eq!(ask(endpoint, None).unwrap().text, "ok");
    let wire = seen.recv().unwrap();
    let sent: Value = serde_json::from_str(&wire[wire.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert!(sent.get("reasoning_effort").is_none(), "{sent}");

    let (endpoint, seen) = engine("200 OK", "application/json", r#"{"choices":[{"message":{"content":"fast"},"finish_reason":"stop"}]}"#);
    let mut target = custom_target(endpoint, None);
    target.reasoning_effort = normalize_reasoning_effort(Some("none"));
    let reply = tauri::async_runtime::block_on(request(&DefaultHooks, &target, instruction_and_text("Translate.", "hello"), Wait::Whole, None)).unwrap();
    assert_eq!(reply.text, "fast");
    let wire = seen.recv().unwrap();
    let sent: Value = serde_json::from_str(&wire[wire.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert_eq!(sent["reasoning_effort"], "none");
}

#[test]
fn engines_judge_a_local_custom_address_from_saved_settings_without_reading_the_keychain() {
    {
        let _scope = HostTestScope::new(Some(json!({ "customBaseUrl": " http://127.0.0.1:11434/v1 " })));
        assert!(engines().unwrap().engines.contains(&EngineSecret { engine: "custom", has_secret: true }));
    }
    let _scope = HostTestScope::new(Some(json!({ "customBaseUrl": "https://api.example.com/v1" })));
    address::save("http://localhost:11434/v1").unwrap();
    assert!(!engines().unwrap().engines.contains(&EngineSecret { engine: "custom", has_secret: true }));
}

#[test]
fn saved_settings_parse_provider_models_images_and_per_model_reasoning_effort() {
    let raw = json!({
        "app": "fuyu",
        "version": 1,
        "keys": {
            "fuyu-translation-settings": json!({
                "provider": "siliconflow",
                "models": { "siliconflow": "Qwen/Qwen3-8B", "deepseek": "  " },
                "imageModels": ["siliconflow:Qwen/Qwen3-8B", "deepseek:", "invalid"],
                "reasoningEfforts": {
                    "siliconflow:Qwen/Qwen3-8B": "low",
                    "deepseek:": "none",
                    "openai:gpt-5": "default",
                    "openai:bad": "xhigh"
                },
                "reasoningEffort": "high"
            }).to_string()
        }
    })
    .to_string();
    let parsed = SavedSettings::parse_settings_file(&raw);
    assert_eq!(parsed.default_engine(), DefaultEngine { provider: "siliconflow".into(), model: Some("Qwen/Qwen3-8B".into()) });
    let default_choice = parsed.resolve_for_host(None, None);
    assert_eq!(default_choice.provider, "siliconflow");
    assert_eq!(default_choice.model.as_deref(), Some("Qwen/Qwen3-8B"));
    assert_eq!(default_choice.reasoning_effort.as_deref(), Some("low"));
    assert!(default_choice.images);

    let deepseek_default_model = parsed.resolve_for_host(Some("deepseek"), None);
    assert_eq!(deepseek_default_model.provider, "deepseek");
    assert_eq!(deepseek_default_model.model, None);
    assert_eq!(deepseek_default_model.reasoning_effort.as_deref(), Some("none"));
    assert!(deepseek_default_model.images);

    let explicit_deepseek_flash = parsed.resolve_for_host(Some("deepseek"), Some("deepseek-flash"));
    assert_eq!(explicit_deepseek_flash.reasoning_effort, None);
    assert!(!explicit_deepseek_flash.images);

    let default_effort = parsed.resolve_for_host(Some("openai"), Some("gpt-5"));
    assert_eq!(default_effort.reasoning_effort, None);
    assert_eq!(parsed.resolve_for_host(Some("openai"), Some("bad")).reasoning_effort, None);
}

#[test]
fn legacy_global_reasoning_effort_applies_only_to_current_provider_and_model_when_map_is_absent() {
    let legacy = SavedSettings::parse_translation_json(
        &json!({
            "provider": "custom",
            "models": { "custom": "qwen3.5:4b", "openai": "gpt-5" },
            "reasoningEffort": "none"
        })
        .to_string(),
    );
    assert_eq!(legacy.resolve_for_host(None, None).reasoning_effort.as_deref(), Some("none"));
    assert_eq!(legacy.resolve_for_host(Some("custom"), Some("qwen3.5:4b")).reasoning_effort.as_deref(), Some("none"));
    assert_eq!(legacy.resolve_for_host(Some("custom"), Some("other")).reasoning_effort, None);
    assert_eq!(legacy.resolve_for_host(Some("openai"), Some("gpt-5")).reasoning_effort, None);

    let migrated_empty = SavedSettings::parse_translation_json(
        &json!({
            "provider": "custom",
            "models": { "custom": "qwen3.5:4b" },
            "reasoningEfforts": {},
            "reasoningEffort": "none"
        })
        .to_string(),
    );
    assert_eq!(migrated_empty.resolve_for_host(None, None).reasoning_effort, None);
}

#[test]
fn purpose_overrides_route_translate_ask_and_vision_independently() {
    use fuyu_kernel::translation::saved_settings::AiPurpose;

    let parsed = SavedSettings::parse_translation_json(
        &json!({
            "provider": "siliconflow",
            "models": { "siliconflow": "Qwen/Qwen3-8B", "deepseek": "deepseek-chat", "openai": "gpt-4o" },
            "imageModels": ["openai:gpt-4o"],
            "reasoningEfforts": { "deepseek:deepseek-chat": "none", "openai:gpt-4o": "low" },
            "overrides": {
                "translate": { "provider": "deepseek", "model": "" },
                "ask": { "provider": "openai", "model": "gpt-4.1" },
                "vision": { "provider": "openai", "model": "gpt-4o" }
            }
        })
        .to_string(),
    );

    let translate = parsed.resolve_for_host_purpose(AiPurpose::Translate, None, None);
    assert_eq!(translate.provider, "deepseek");
    assert_eq!(translate.model.as_deref(), Some("deepseek-chat"));
    assert_eq!(translate.reasoning_effort.as_deref(), Some("none"));
    assert!(!translate.images);

    let ask = parsed.resolve_for_host_purpose(AiPurpose::Ask, None, None);
    assert_eq!(ask.provider, "openai");
    assert_eq!(ask.model.as_deref(), Some("gpt-4.1"));
    assert_eq!(ask.reasoning_effort, None);
    assert!(!ask.images);

    let vision = parsed.resolve_for_host_purpose(AiPurpose::Vision, None, None);
    assert_eq!(vision.provider, "openai");
    assert_eq!(vision.model.as_deref(), Some("gpt-4o"));
    assert_eq!(vision.reasoning_effort.as_deref(), Some("low"));
    assert!(vision.images);

    let explicit = parsed.resolve_for_host_purpose(AiPurpose::Translate, Some("siliconflow"), Some("Qwen/Qwen3-8B"));
    assert_eq!(explicit.provider, "siliconflow");
    assert_eq!(explicit.model.as_deref(), Some("Qwen/Qwen3-8B"));

    let invalid = SavedSettings::parse_translation_json(
        &json!({
            "provider": "siliconflow",
            "models": { "siliconflow": "Qwen/Qwen3-8B" },
            "overrides": {
                "ask": { "provider": "ecdict", "model": "" },
                "vision": { "provider": "unknown-plugin", "model": "v1" }
            }
        })
        .to_string(),
    );
    assert_eq!(invalid.resolve_for_host_purpose(AiPurpose::Ask, None, None).provider, "siliconflow");
    assert_eq!(invalid.resolve_for_host_purpose(AiPurpose::Vision, None, None).provider, "siliconflow");
}

#[test]
fn host_methods_use_saved_settings_and_reasoning_effort() {
    let _scope = HostTestScope::new(Some(json!({
        "provider": "custom",
        "models": { "custom": "qwen3.5:4b" },
        "imageModels": ["custom:qwen3.5:4b"],
        "reasoningEfforts": { "custom:qwen3.5:4b": "none" }
    })));
    tauri::async_runtime::block_on(save_translation_secret(SECRET.into(), Some("deepseek".into()))).unwrap();

    let mut host = Host::start();
    assert_eq!(
        host.ok("translator.defaultEngine", Value::Null),
        json!({ "provider": "custom", "model": "qwen3.5:4b" })
    );

    let (translate_endpoint, translate_seen) = engine("200 OK", "application/json", r#"{"choices":[{"message":{"content":"你好"},"finish_reason":"stop"}]}"#);
    let translate_base = translate_endpoint.as_str().trim_end_matches("/chat/completions").to_string();
    address::save(&translate_base).unwrap();

    let status = host.ok("translator.askStatus", json!({}));
    assert_eq!(status, json!({ "engine": "custom", "ready": true, "local": true, "images": true }));

    let translated = host.ok("translator.translate", json!({ "text": "hello", "direction": "auto" }));
    assert_eq!(translated, json!({ "text": "你好", "engine": "custom" }));
    let wire = translate_seen.recv_timeout(Duration::from_secs(5)).unwrap();
    let sent: Value = serde_json::from_str(&wire[wire.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert_eq!(sent["model"], "qwen3.5:4b");
    assert_eq!(sent["reasoning_effort"], "none");

    let (rewrite_endpoint, rewrite_seen) = engine("200 OK", "application/json", r#"{"choices":[{"message":{"content":"Polished."},"finish_reason":"stop"}]}"#);
    address::save(rewrite_endpoint.as_str().trim_end_matches("/chat/completions")).unwrap();
    let rewritten = host.ok("translator.rewrite", json!({ "text": "hey", "task": "polish" }));
    assert_eq!(rewritten, json!({ "text": "Polished.", "engine": "custom" }));
    let wire = rewrite_seen.recv_timeout(Duration::from_secs(5)).unwrap();
    let sent: Value = serde_json::from_str(&wire[wire.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert_eq!(sent["model"], "qwen3.5:4b");
    assert_eq!(sent["reasoning_effort"], "none");

    let (ask_endpoint, ask_seen) = engine("200 OK", "application/json", r#"{"choices":[{"message":{"content":"4"},"finish_reason":"stop"}]}"#);
    address::save(ask_endpoint.as_str().trim_end_matches("/chat/completions")).unwrap();
    let answered = host.ok("translator.ask", json!({ "messages": [{ "role": "user", "text": "2+2" }] }));
    assert_eq!(answered, json!({ "text": "4", "engine": "custom", "local": true }));
    let wire = ask_seen.recv_timeout(Duration::from_secs(5)).unwrap();
    let sent: Value = serde_json::from_str(&wire[wire.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert_eq!(sent["model"], "qwen3.5:4b");
    assert_eq!(sent["reasoning_effort"], "none");
}

#[test]
fn host_default_engine_follows_the_service_picked_for_the_purpose() {
    let _scope = HostTestScope::new(Some(json!({
        "provider": "deepl",
        "models": { "deepl": "pro", "openai": "gpt-4.1" },
        "overrides": {
            "ask": { "provider": "openai", "model": "" },
            "translate": { "provider": "siliconflow", "model": "Qwen/Qwen3-8B" }
        }
    })));
    let mut host = Host::start();
    let mut picked = |purpose: &str| host.ok("translator.defaultEngine", json!({ "purpose": purpose }));
    assert_eq!(picked("ask"), json!({ "provider": "openai", "model": "gpt-4.1" }));
    assert_eq!(picked("translate"), json!({ "provider": "siliconflow", "model": "Qwen/Qwen3-8B" }));
    assert_eq!(picked("vision"), json!({ "provider": "deepl", "model": "pro" }));
    assert_eq!(picked("something-new"), json!({ "provider": "deepl", "model": "pro" }));
    assert_eq!(host.ok("translator.defaultEngine", Value::Null), json!({ "provider": "deepl", "model": "pro" }));
}

#[test]
fn host_ask_status_uses_saved_non_deepseek_provider_without_deepseek_key() {
    let _scope = HostTestScope::new(Some(json!({
        "provider": "siliconflow",
        "models": { "siliconflow": "Qwen/Qwen3-8B" },
        "imageModels": ["siliconflow:Qwen/Qwen3-8B"]
    })));
    tauri::async_runtime::block_on(save_translation_secret(SECRET.into(), Some("siliconflow".into()))).unwrap();
    let mut host = Host::start();
    assert_eq!(
        host.ok("translator.askStatus", json!({})),
        json!({ "engine": "siliconflow", "ready": true, "local": false, "images": true })
    );
    assert_eq!(
        host.ok("translator.askStatus", json!({ "provider": "deepseek" })),
        json!({ "engine": "deepseek", "ready": false, "local": false, "images": false })
    );
}

#[test]
fn async_secret_address_and_ai_status_commands_roundtrip_and_validate() {
    let _scope = HostTestScope::new(None);
    tauri::async_runtime::block_on(async {
        assert!(!has_translation_secret(Some("deepseek".into())).await.unwrap());
        assert_eq!(
            save_translation_secret("   ".into(), Some("deepseek".into())).await.unwrap_err().code(),
            "translation.key"
        );
        assert_eq!(
            ai_status(Some("deepseek".into()), None, None).await.unwrap(),
            Readiness { engine: "deepseek", ready: false, local: false }
        );

        save_translation_secret(SECRET.into(), Some("deepseek".into())).await.unwrap();
        assert!(has_translation_secret(Some("deepseek".into())).await.unwrap());
        assert_eq!(
            ai_status(Some("deepseek".into()), None, None).await.unwrap(),
            Readiness { engine: "deepseek", ready: true, local: false }
        );

        delete_translation_secret(Some("deepseek".into())).await.unwrap();
        assert!(!has_translation_secret(Some("deepseek".into())).await.unwrap());

        assert_eq!(
            save_translation_custom_address("a".repeat(2_100)).await.unwrap_err().code(),
            "translation.urlLong"
        );
        save_translation_custom_address("http://127.0.0.1:11434/v1".into()).await.unwrap();
        assert_eq!(
            ai_status(Some("custom".into()), None, Some("qwen3.5:4b".into())).await.unwrap(),
            Readiness { engine: "custom", ready: true, local: true }
        );
    });
}

#[test]
fn parses_translation_target_shortcuts_and_falls_back_to_window_when_island_is_closed() {
    assert!(parse_translation_target_is_island(None));
    assert!(parse_translation_target_is_island(Some(r#"{"translationTarget":"island"}"#)));
    assert!(!parse_translation_target_is_island(Some(r#"{"translationTarget":"window"}"#)));
    assert!(should_open_in_island(true, true));
    assert!(!should_open_in_island(true, false));
    assert!(!should_open_in_island(false, true));

    assert_eq!(
        parse_translation_shortcuts(None),
        (DEFAULT_SHORTCUT.to_owned(), DEFAULT_SELECTION_SHORTCUT.to_owned())
    );
    assert_eq!(
        parse_translation_shortcuts(Some(r#"{"shortcut":"Alt+T","selectionShortcut":""}"#)),
        ("Alt+T".to_owned(), String::new())
    );
    assert_eq!(parse_translation_custom_address(None), None);
    assert_eq!(
        parse_translation_custom_address(Some(r#"{"customBaseUrl":" https://api.example.com/v1 "}"#)).as_deref(),
        Some("https://api.example.com/v1")
    );
}

#[test]
fn opening_the_translator_leaves_private_clipboard_content_alone_but_a_paste_still_reads_it() {
    let held = || Ok(Some("482913".to_string()));
    let untouched = || -> Result<Option<String>, UserError> { panic!("private content was read") };
    assert_eq!(read_for_panel(true, || true, untouched).unwrap(), None);
    assert_eq!(read_for_panel(true, || false, held).unwrap().as_deref(), Some("482913"));
    assert_eq!(read_for_panel(false, || true, held).unwrap().as_deref(), Some("482913"));

    let checks = std::cell::Cell::new(0);
    let is_private_meanwhile = || checks.replace(checks.get() + 1) == 1;
    assert_eq!(read_for_panel(true, is_private_meanwhile, held).unwrap(), None);
}
