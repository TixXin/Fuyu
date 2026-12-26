mod answers;

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fmt::Display;
use std::io::{BufRead, BufReader, Read, Write, read_to_string};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use fuyu_relay::new_id;
use serde::Deserialize;
use serde_json::{Value, json};

const SOON: Duration = Duration::from_secs(30);
const DEVELOPING: &str = "com.tixxin.fuyu-next.dev";
const RELEASED: Option<&str> = option_env!("FUYU_RELEASE_NAME");
const MAC: bool = cfg!(target_os = "macos");
const PROGRAM: &[&str] =
    if cfg!(windows) { &["浮屿 app", "bin", "fuyu.exe"] } else if MAC { &["我的 Fuyu.app", "Contents", "MacOS", "fuyu-cli"] } else { &["bin", "fuyu"] };
const ROAMING: &[&str] = &["AppData", "Roaming"];
const APP_DATA: &[&str] = if cfg!(windows) { ROAMING } else if MAC { &["Library", "Application Support"] } else { &[".config"] };

const CLAUDE_CODE: &str = r#"{
  "numStartups": 3,
  "mcpServers": {
    "fuyu": {
      "args": [
        "mcp"
      ],
      "command": <fuyu>,
      "env": {},
      "type": "stdio"
    }
  }
}
"#;
const CODEX: &str = r#"model = "gpt-5"

[mcp_servers.github]
command = "gh-mcp"

# BEGIN Fuyu MCP
[mcp_servers.fuyu]
command = <fuyu>
args = ["mcp"]
tool_timeout_sec = 630
# END Fuyu MCP
"#;
const CURSOR: &str = r#"{
  "mcpServers": {
    "fuyu": {
      "args": [
        "mcp"
      ],
      "command": <fuyu>
    }
  }
}
"#;
const LOCAL_API: &str = r#"{
  "enabled": true,
  "allowWrite": false,
  "allowNotify": true,
  "allowActivities": true,
  "port": <port>,
  "token": "<token>"
}"#;
const HEALTHY: &str = r#"{
  "allowActivities": true,
  "allowNotify": true,
  "allowWrite": false,
  "apiVersion": 1,
  "app": "Fuyu",
  "version": "0.4.2"
}
"#;

fn forecast() -> Value {
    json!({
        "name": "fuyu_weather__forecast",
        "title": "Forecast",
        "description": "[From the Fuyu plugin \"Weather\" (@fuyu/weather)] The weather of the next days.",
        "inputSchema": { "type": "object", "properties": { "city": { "type": "string" } } },
        "annotations": { "readOnlyHint": true },
        "plugin": "@fuyu/weather",
    })
}

struct Island {
    port: u16,
    token: String,
    after: Duration,
    asked: Mutex<Vec<(String, Value)>>,
    more: Condvar,
    script: Mutex<VecDeque<Value>>,
}

impl Island {
    fn open() -> Arc<Self> {
        Self::answering(Duration::ZERO)
    }

    fn answering(after: Duration) -> Arc<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = [new_id().unwrap(), new_id().unwrap()].concat();
        let island = Arc::new(Self { port, token, after, asked: Mutex::default(), more: Condvar::new(), script: Mutex::default() });
        let open = Arc::clone(&island);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let island = Arc::clone(&open);
                thread::spawn(move || island.serve(&stream));
            }
        });
        island
    }

    fn serve(&self, mut stream: &TcpStream) {
        stream.set_read_timeout(Some(SOON)).unwrap();
        let mut reader = BufReader::new(stream);
        let head: Vec<String> = reader.by_ref().lines().map_while(Result::ok).take_while(|line| !line.is_empty()).collect();
        let given = |name: &str| {
            let mut values = head.iter().filter_map(|line| line.split_once(':')).filter(|(given, _)| given.eq_ignore_ascii_case(name));
            values.next().map_or("", |(_, value)| value.trim())
        };
        let what = head.first().and_then(|line| line.strip_suffix(" HTTP/1.1")).unwrap_or_default();
        let mut body = String::new();
        reader.take(given("Content-Length").parse().unwrap_or(0).min(64 * 1024)).read_to_string(&mut body).unwrap();
        let (status, said) = if !["127.0.0.1", "localhost"].iter().any(|host| given("Host") == format!("{host}:{}", self.port)) {
            (403, json!("Unexpected Host header."))
        } else if given("Authorization") != format!("Bearer {}", self.token) {
            (401, json!("Missing or wrong access token."))
        } else {
            self.asked.lock().unwrap().push((what.to_owned(), serde_json::from_str(&body).unwrap_or(Value::Null)));
            self.more.notify_all();
            thread::sleep(self.after);
            let scripted = self.script.lock().unwrap().pop_front();
            match scripted {
                Some(Value::String(whole)) => return drop(stream.write_all(whole.as_bytes())),
                Some(mut reply) => (reply["status"].as_u64().unwrap(), reply["said"].take()),
                None => self.answer(what),
            }
        };
        let fine = status == 200;
        let said = json!({ "ok": fine, (if fine { "data" } else { "error" }): said }).to_string();
        let head = format!("HTTP/1.1 {status} \r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}", said.len());
        stream.write_all(format!("{head}\r\n\r\n{said}").as_bytes()).ok();
    }

    fn answer(&self, what: &str) -> (u64, Value) {
        match what {
            "GET /v1/health" => (200, serde_json::from_str(HEALTHY).unwrap()),
            "GET /v1/mcp/tools" => (200, json!({ "tools": [forecast()] })),
            "POST /v1/mcp/tools/call" if !self.after.is_zero() => (200, json!({ "text": "晴" })),
            "POST /v1/mcp/tools/call" => {
                self.wait_for("POST /v1/mcp/tools/cancel");
                (502, json!("The call was cancelled."))
            }
            "POST /v1/mcp/tools/cancel" => (200, json!({ "canceled": true })),
            "POST /v1/notify" => (200, json!({ "shown": true, "receivedAt": 1_763_540_000_000_u64 })),
            "POST /v1/todos" => (403, json!("Changes are turned off in Fuyu settings.")),
            "PUT /v1/activities/pressed" | "PUT /v1/activities/ended" | "PUT /v1/activities/late" => (200, json!({ "created": true })),
            "GET /v1/activities/pressed/wait?timeout=1" | "GET /v1/activities/pressed/wait?timeout=60" => (200, json!({ "event": "pressed", "button": "go" })),
            "POST /v1/ask" => (200, json!({ "status": "answered", "option": "yes" })),
            "POST /v1/clipboard/c1" => (200, json!({ "status": "allowed" })),
            "GET /v1/activities/ended/wait?timeout=1" => (200, json!({ "event": "ended", "state": "failed" })),
            "GET /v1/activities/late/wait?timeout=1" => {
                thread::sleep(Duration::from_secs(1));
                (200, json!({ "event": "timeout", "state": "waiting" }))
            }
            _ => (404, json!("Unknown path.")),
        }
    }

    fn asked(&self) -> Vec<(String, Value)> {
        self.asked.lock().unwrap().clone()
    }

    fn wait_for(&self, what: &str) -> Value {
        let missing = |asked: &mut Vec<(String, Value)>| asked.iter().all(|(asked, _)| asked != what);
        drop(self.more.wait_timeout_while(self.asked.lock().unwrap(), SOON, missing).unwrap());
        let found = self.asked().into_iter().find(|(asked, _)| asked == what);
        found.unwrap_or_else(|| panic!("nobody asked for {what}")).1
    }
}

struct Computer {
    folder: PathBuf,
    home: PathBuf,
    program: PathBuf,
    settings: PathBuf,
    island: Arc<Island>,
}

impl Computer {
    fn new() -> Self {
        Self::with(Island::open())
    }

    fn with(island: Arc<Island>) -> Self {
        let folder = std::env::temp_dir().join(format!("fuyu-old-settings-{}", new_id().unwrap()));
        let (home, program) = (folder.join("小明"), below(&folder, PROGRAM));
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        let built = env!("CARGO_BIN_EXE_fuyu");
        let linked = cfg!(target_os = "linux") && std::fs::hard_link(built, &program).is_ok();
        if !linked {
            std::fs::copy(built, &program).unwrap();
        }
        let settings = keep(&below(&home, APP_DATA).join(RELEASED.unwrap_or(DEVELOPING)), &island, &island.token);
        Self { folder, home, program, settings, island }
    }

    fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        command.env_clear().envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)));
        command.env("HOME", &self.home).env("USERPROFILE", &self.home).env("APPDATA", below(&self.home, ROAMING));
        command.current_dir(&self.folder).stdin(Stdio::piped()).stdout(Stdio::piped());
        command
    }

    fn run(&self, args: &[impl AsRef<OsStr>]) -> (Option<i32>, String, String) {
        let mut fuyu = Running(self.command(&self.program).args(args).stderr(Stdio::piped()).spawn().unwrap());
        let code = fuyu.end();
        let printed = read_to_string(fuyu.0.stdout.take().unwrap()).unwrap();
        (code, printed, read_to_string(fuyu.0.stderr.take().unwrap()).unwrap())
    }

    fn launch(&self, settings: &str, read: fn(&str) -> Entry) -> Agent {
        let entry = read(&settings.replace("<fuyu>", &quoted(&self.program)));
        let mut fuyu = Running(self.command(entry.command).args(entry.args).spawn().unwrap());
        let printed = BufReader::new(fuyu.0.stdout.take().unwrap());
        let (tell, lines) = mpsc::channel();
        thread::spawn(move || printed.lines().map_while(Result::ok).try_for_each(|line| tell.send(line)));
        Agent { fuyu, lines, asked: 0 }
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).ok();
    }
}

fn below(folder: &Path, names: &[&str]) -> PathBuf {
    names.iter().fold(folder.to_owned(), |path, name| path.join(name))
}

fn quoted(path: &Path) -> String {
    serde_json::to_string(&path.display().to_string()).unwrap()
}

fn keep(folder: &Path, island: &Island, token: &str) -> PathBuf {
    std::fs::create_dir_all(folder).unwrap();
    let file = folder.join("local-api.json");
    std::fs::write(&file, LOCAL_API.replace("<port>", &island.port.to_string()).replace("<token>", token)).unwrap();
    file
}

#[derive(Deserialize)]
struct Entry {
    command: String,
    args: Vec<String>,
}

fn from_json(settings: &str) -> Entry {
    let mut settings: Value = serde_json::from_str(settings).unwrap();
    serde_json::from_value(settings["mcpServers"]["fuyu"].take()).unwrap()
}

fn from_toml(settings: &str) -> Entry {
    let settings: toml::Table = toml::from_str(settings).unwrap();
    settings["mcp_servers"]["fuyu"].clone().try_into().unwrap()
}

struct Running(Child);

impl Running {
    fn end(&mut self) -> Option<i32> {
        drop(self.0.stdin.take());
        let begun = Instant::now();
        while self.0.try_wait().unwrap().is_none() {
            assert!(begun.elapsed() < SOON, "it is still running");
            thread::sleep(Duration::from_millis(10));
        }
        self.0.wait().unwrap().code()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

struct Agent {
    fuyu: Running,
    lines: Receiver<String>,
    asked: u64,
}

impl Agent {
    fn say(&mut self, message: &impl Display) {
        writeln!(self.fuyu.0.stdin.as_mut().unwrap(), "{message}").unwrap();
    }

    fn ask(&mut self, method: &str, params: &Value) -> Value {
        let id = self.asked;
        self.asked += 1;
        self.say(&json!({ "method": method, "params": params, "jsonrpc": "2.0", "id": id }));
        let mut answer = self.hear();
        assert_eq!((&answer["id"], answer.get("error")), (&json!(id), None), "{method}");
        answer["result"].take()
    }

    fn hear(&self) -> Value {
        let line = self.lines.recv_timeout(SOON).unwrap_or_else(|why| panic!("no answer: {why}"));
        serde_json::from_str(&line).unwrap()
    }

    fn leave(mut self) -> (Option<i32>, Vec<String>) {
        let code = self.fuyu.end();
        (code, std::iter::from_fn(|| self.lines.recv_timeout(SOON).ok()).collect())
    }
}

fn it_goes_on_as_before(mut agent: Agent, island: &Island, client: &Value, source: &str, name: &str) {
    let hello = agent.ask("initialize", &json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": client }));
    assert_eq!((&hello["protocolVersion"], &hello["serverInfo"]["name"]), (&json!("2025-11-25"), &json!("fuyu")));
    agent.say(&json!({ "method": "notifications/initialized", "jsonrpc": "2.0" }));

    let mut tools: Vec<Value> = serde_json::from_str(include_str!("../samples/mcp-tools.json")).unwrap();
    let mut of_a_plugin = forecast();
    of_a_plugin.as_object_mut().unwrap().remove("plugin");
    tools.push(of_a_plugin);
    assert_eq!(agent.ask("tools/list", &json!({})), json!({ "tools": tools }));

    let message = json!({ "title": "构建通过", "body": "main 分支 3 分 12 秒", "durationMs": 8000 });
    let shown = agent.ask("tools/call", &json!({ "name": "notify", "arguments": message }));
    assert_eq!(shown, json!({ "content": [{ "type": "text", "text": "Shown on the Fuyu island." }] }));

    let refused = agent.ask("tools/call", &json!({ "name": "add_todo", "arguments": { "title": "写周报" } }));
    let why = "Fuyu refused: Changes are turned off in Fuyu settings. Turn on \"Allow changes to todos, notes and agent status\" in Fuyu > Settings > Local API.";
    assert_eq!(refused, json!({ "content": [{ "type": "text", "text": why }], "isError": true }));

    assert_eq!(agent.leave(), (Some(0), Vec::new()));
    let sent = json!({ "source": source, "name": name, "title": "构建通过", "body": "main 分支 3 分 12 秒", "durationMs": 8000 });
    let asked = [("GET /v1/mcp/tools", Value::Null), ("POST /v1/notify", sent), ("POST /v1/todos", json!({ "title": "写周报" }))];
    assert_eq!(island.asked(), asked.map(|(what, body)| (what.to_owned(), body)));
}

#[test]
fn claude_code_goes_on_with_the_entry_the_old_version_wrote() {
    let computer = Computer::new();
    let client = json!({ "name": "claude-code", "title": "Claude Code", "version": "2.1.358", "websiteUrl": "https://claude.com/claude-code" });
    it_goes_on_as_before(computer.launch(CLAUDE_CODE, from_json), &computer.island, &client, "mcp-claude-code", "Claude Code");
}

#[test]
fn codex_goes_on_with_the_block_the_old_version_wrote() {
    let computer = Computer::new();
    let client = json!({ "name": "codex-mcp-client", "title": "Codex", "version": "0.173.0" });
    it_goes_on_as_before(computer.launch(CODEX, from_toml), &computer.island, &client, "mcp-codex-mcp-client", "Codex");
}

#[test]
fn cursor_goes_on_with_the_entry_the_old_version_wrote() {
    let computer = Computer::new();
    let client = json!({ "name": "cursor-vscode", "version": "1.0.0" });
    it_goes_on_as_before(computer.launch(CURSOR, from_json), &computer.island, &client, "mcp-cursor-vscode", "cursor-vscode");
}

#[test]
fn an_entry_of_an_old_development_build_leads_to_the_file_it_names() {
    let (computer, developing) = (Computer::new(), Island::open());
    let file = keep(&computer.home.join("浮屿 lane-1"), &developing, &developing.token);
    let settings = CODEX.replace(r#"["mcp"]"#, &format!(r#"["mcp", "--config", {}]"#, quoted(&file)));
    let client = json!({ "name": "codex-mcp-client", "title": "Codex", "version": "0.173.0" });
    it_goes_on_as_before(computer.launch(&settings, from_toml), &developing, &client, "mcp-codex-mcp-client", "Codex");
    assert!(computer.island.asked().is_empty());
}

#[test]
fn a_call_the_user_stops_is_stopped_in_the_plugin_and_never_answered() {
    let computer = Computer::new();
    let mut agent = computer.launch(CLAUDE_CODE, from_json);
    let wanted = json!({ "name": "fuyu_weather__forecast", "arguments": { "city": "深圳" } });
    agent.say(&json!({ "method": "tools/call", "params": wanted, "jsonrpc": "2.0", "id": 7 }));
    let call = computer.island.wait_for("POST /v1/mcp/tools/call");
    let own = call["callId"].as_str().unwrap();
    assert_eq!(call, json!({ "name": "fuyu_weather__forecast", "arguments": { "city": "深圳" }, "callId": own }));
    agent.say(&json!({ "method": "notifications/cancelled", "params": { "requestId": 7, "reason": "user" }, "jsonrpc": "2.0" }));
    assert_eq!(computer.island.wait_for("POST /v1/mcp/tools/cancel"), json!({ "callId": own }));
    assert_eq!(agent.ask("ping", &json!({})), json!({}));
    assert_eq!(agent.leave(), (Some(0), Vec::new()));
}

#[test]
fn the_program_holds_the_name_it_goes_by_and_not_the_other() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_fuyu")).unwrap();
    let holds = |name: &str| program.windows(name.len()).any(|part| part == name.as_bytes());
    assert!(holds(RELEASED.unwrap_or(DEVELOPING)));
    assert_eq!(holds(DEVELOPING), RELEASED.is_none());
}

#[test]
fn health_prints_what_fuyu_says_and_fails_with_a_token_that_is_out_of_date() {
    let computer = Computer::new();
    assert_eq!(computer.run(&["health"]), (Some(0), HEALTHY.to_owned(), String::new()));
    let file = keep(&computer.home.join("before"), &computer.island, "out-of-date");
    let (code, printed, why) = computer.run(&["health", "--config", file.to_str().unwrap()]);
    assert_eq!((code, printed.as_str()), (Some(1), ""));
    assert!(why.starts_with("Fuyu rejected the access token in local-api.json."), "{why}");
}

#[test]
fn a_script_learns_from_the_exit_code_what_became_of_its_question() {
    let computer = Computer::new();
    for (id, code, printed, why) in [
        ("pressed", 0, "go\n", ""),
        ("ended", 3, "", "The activity ended (failed) before a button was pressed.\n"),
        ("late", 4, "", "No button was pressed in time.\n"),
    ] {
        let words = ["--title", "部署到生产？", "--state", "waiting", "--button", "go=部署", "--button", "no=算了", "--wait-button", "--timeout", "1"];
        let run = computer.run(&[&["activity", "start", id][..], &words].concat());
        assert_eq!(run, (Some(code), printed.to_owned(), why.to_owned()), "{id}");
        let buttons = json!([{ "id": "go", "label": "部署" }, { "id": "no", "label": "算了" }]);
        let sent = json!({ "title": "部署到生产？", "state": "waiting", "buttons": buttons, "source": "cli" });
        assert_eq!(computer.island.wait_for(&format!("PUT /v1/activities/{id}")), sent);
    }
}
