#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use fuyu_kernel::{
    events::RecordedEvents,
    local_api::{self, LocalApiHost, LocalApiSetup, CONFIG_FILE_NAME},
    runtime::{Kernel, KernelEnv},
};
use serde_json::{json, Value};

const PLUGIN: &str = "local-api";
const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];

struct HeadlessHost(Arc<Kernel>);

impl LocalApiHost for HeadlessHost {
    fn kernel(&self) -> Option<&Kernel> {
        Some(&self.0)
    }
}

struct Client {
    port: u16,
    token: String,
}

impl Client {
    fn saved_in(path: &Path) -> Self {
        let config = saved(path);
        Self { port: u16::try_from(config["port"].as_u64().unwrap()).unwrap(), token: config["token"].as_str().unwrap().to_owned() }
    }

    fn raw(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, Value) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut request = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str("\r\n");
        request.push_str(body);
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (head, body) = reply.split_once("\r\n\r\n").unwrap();
        assert!(head.contains("application/json; charset=utf-8"), "{head}");
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, serde_json::from_str(body).unwrap())
    }

    fn call(&self, method: &str, path: &str, body: &str) -> (u16, Value) {
        let host = format!("127.0.0.1:{}", self.port);
        let bearer = format!("Bearer {}", self.token);
        self.raw(method, path, &[("Host", &host), ("Authorization", &bearer)], body)
    }
}

fn saved(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-kernel-local-api-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn refused(error: &str) -> Value {
    json!({ "ok": false, "error": error })
}

fn outside_address() -> Option<String> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_loopback() && !address.is_unspecified()).then(|| address.to_string())
}

#[test]
fn the_local_api_keeps_its_guards_and_only_serves_its_own_routes() {
    let dir = temp_dir();
    let path = dir.join(CONFIG_FILE_NAME);
    let taken = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let taken_port = taken.local_addr().unwrap().port();
    fs::write(&path, json!({ "port": taken_port }).to_string()).unwrap();

    let events = RecordedEvents::default();
    let env = KernelEnv::headless_with_foundation(Arc::new(events.clone()));
    let kernel = Arc::new(Kernel::headless(dir.clone(), env.clone()).unwrap());
    kernel.todos().open_or_create("2026-12-13").unwrap();
    env.builtins.switch(PLUGIN, false).unwrap();
    local_api::init(LocalApiSetup {
        path: path.clone(),
        mirror: None,
        version: "9.9.9".into(),
        env: env.clone(),
        host: Arc::new(HeadlessHost(Arc::clone(&kernel))),
    })
    .unwrap();

    let idle = saved(&path);
    assert_eq!((&idle["enabled"], &idle["allowWrite"], &idle["allowNotify"], &idle["allowActivities"]), (&json!(false), &json!(false), &json!(false), &json!(false)));
    assert_eq!(serde_json::to_value(local_api::info().unwrap()).unwrap()["running"], false);

    env.builtins.switch(PLUGIN, true).unwrap();
    let client = Client::saved_in(&path);
    assert_ne!(client.port, taken_port, "a taken port is left to its owner");
    if let Some(address) = outside_address() {
        assert!(TcpStream::connect_timeout(&format!("{address}:{}", client.port).parse().unwrap(), Duration::from_millis(500)).is_err(), "only the loopback address listens");
    }

    let host = format!("127.0.0.1:{}", client.port);
    let bearer = format!("Bearer {}", client.token);
    assert_eq!(client.raw("GET", "/v1/health", &[("Host", &host)], ""), (401, refused("Missing or wrong access token.")));
    assert_eq!(client.raw("GET", "/v1/health", &[("Host", &host), ("Authorization", "Bearer nope")], ""), (401, refused("Missing or wrong access token.")));
    assert_eq!(client.raw("GET", "/v1/no-such-path", &[("Host", &host)], ""), (401, refused("Missing or wrong access token.")));
    assert_eq!(client.raw("GET", "/v1/health", &[("Host", "evil.example"), ("Authorization", &bearer)], ""), (403, refused("Unexpected Host header.")));
    assert_eq!(
        client.raw("GET", "/v1/health", &[("Host", &host), ("Origin", "https://evil.example"), ("Authorization", &bearer)], ""),
        (403, refused("Requests from web pages are not allowed."))
    );
    assert_eq!(client.call("POST", "/v1/todos", &"x".repeat(64 * 1024 + 1)), (413, refused("The body is too large.")));

    assert_eq!(
        client.call("GET", "/v1/health", ""),
        (200, json!({ "ok": true, "data": { "app": "Fuyu", "version": "9.9.9", "apiVersion": 1, "allowWrite": false, "allowNotify": false, "allowActivities": false } }))
    );
    assert_eq!(client.call("POST", "/v1/todos", r#"{"title":"Buy milk"}"#), (403, refused("Changes are turned off in Fuyu settings.")));
    assert_eq!(client.call("POST", "/v1/notify", r#"{"source":"ci","title":"x"}"#), (403, refused("Messages from the local API are turned off in Fuyu settings.")));
    assert_eq!(client.call("PUT", "/v1/activities/a", r#"{"source":"ci","title":"x"}"#), (403, refused("Activities from the local API are turned off in Fuyu settings.")));

    let unknown = client.call("GET", "/v1/no-such-path", "");
    assert_eq!(unknown, (404, refused("Unknown path.")));
    env.builtins.configure(PLUGIN, "allowWrite", Some(json!(true))).unwrap();
    let before = saved(&path);
    let names = kernel.commands().names();
    for hidden in ["set_builtin_plugin_enabled", "set_plugin_system_grant", "save_settings_changes", "settings.writeKey", "todos.creditFocus", "todos.setHolidayMarks", "todos.setNote"] {
        assert!(names.contains(&hidden), "{hidden} is in the table, so leaving it out of the routes is what keeps it private");
    }
    for name in names {
        for method in METHODS {
            for form in [format!("/v1/{name}"), format!("/{name}"), format!("/v1/commands/{name}")] {
                assert_eq!(client.call(method, &form, r#"{"id":"local-api","enabled":false}"#), unknown, "{method} {form}");
            }
        }
    }
    assert_eq!(saved(&path), before);

    let (status, added) = client.call("POST", "/v1/todos", r#"{"title":"Buy milk"}"#);
    assert_eq!((status, &added["data"]["title"]), (200, &json!("Buy milk")));
    let (_, listed) = client.call("GET", "/v1/todos", "");
    assert_eq!(listed["data"], kernel.call("todos.list", json!({})).unwrap());
    let (status, expected) = kernel.todos().call("todos.add", &json!({ "title": "" })).unwrap().unwrap_err();
    assert_eq!(client.call("POST", "/v1/todos", r#"{"title":""}"#), (status, refused(&expected)));
    assert!(!expected.contains("todos.add"), "the command name stays out of the error");

    env.builtins.switch("todos", false).unwrap();
    assert_eq!(client.call("GET", "/v1/todos", ""), (503, refused("Todos are switched off in Fuyu.")));
    assert_eq!(client.call("POST", "/v1/ask", r#"{"source":"ci","title":"Ship?"}"#), (503, refused("The island is not open.")));

    let blocked = path.with_extension("json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert!(local_api::reset_token().is_err());
    assert_eq!(saved(&path)["token"], json!(client.token));
    assert_eq!(client.call("GET", "/v1/health", "").0, 200, "a token that could not be saved does not replace the one scripts read");
    fs::remove_dir(&blocked).unwrap();

    local_api::reset_token().unwrap();
    assert_eq!(client.call("GET", "/v1/health", ""), (401, refused("Missing or wrong access token.")));
    let renewed = Client::saved_in(&path);
    assert_eq!(renewed.call("GET", "/v1/health", "").0, 200);
    let shown = serde_json::to_string(&local_api::info().unwrap()).unwrap();
    let sent = format!("{:?}", events.take());
    for token in [&client.token, &renewed.token] {
        assert!(!shown.contains(token.as_str()) && !sent.contains(token.as_str()), "the token is not shown to a window");
    }

    env.builtins.switch(PLUGIN, false).unwrap();
    assert_eq!(saved(&path)["enabled"], false);
    assert_eq!(serde_json::to_value(local_api::info().unwrap()).unwrap()["running"], false);
    drop(taken);
    let _ = fs::remove_dir_all(&dir);
}
