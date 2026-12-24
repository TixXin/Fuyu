use fuyu_contracts_ai::usage::Usage;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::Kind;
use fuyu_system_machine::process::{Pid, Run};
use serde_json::{Value, json};

use super::parse;
use crate::{
    host::{Facts, Host, Secret, join},
    http,
};

const DAEMON_DIRS: [&str; 3] = ["antigravity", "antigravity-ide", "antigravity-cli"];
const FILE_LIMIT: u64 = 64 * 1024;
const TIMEOUT_MS: u32 = 2_000;

const MASKED: &str = "***";

pub struct Server {
    pid: u32,
    ports: Vec<u16>,
    csrf: Secret,
}

impl Server {
    pub fn ports(&self) -> &[u16] {
        &self.ports
    }
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().filter(|number| *number > 0)
}

pub fn daemon(text: &str) -> Option<Server> {
    let root: Value = serde_json::from_str(text.trim()).ok()?;
    let pid = number(&root["pid"]).and_then(|pid| u32::try_from(pid).ok())?;
    let port = number(&root["httpPort"])
        .or_else(|| number(&root["http_port"]))
        .or_else(|| number(&root["port"]));
    let port = port.and_then(|port| u16::try_from(port).ok())?;
    let csrf = root["csrfToken"]
        .as_str()
        .or_else(|| root["csrf_token"].as_str())
        .and_then(Secret::new)?;
    Some(Server {
        pid,
        ports: vec![port],
        csrf,
    })
}

fn add(ports: &mut Vec<u16>, port: u16) {
    if port > 0 && !ports.contains(&port) {
        ports.push(port);
    }
}

pub fn from_args(pid: u32, args: &[String], listening: &[u16]) -> Option<Server> {
    let joined = args.join(" ").to_ascii_lowercase();
    if !joined.contains("antigravity") && !joined.contains("agy") {
        return None;
    }
    let mut csrf = None;
    let mut ports = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if let Some(rest) = args[index].strip_prefix("--") {
            let (name, value) = match rest.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => match args.get(index + 1).filter(|next| !next.starts_with("--")) {
                    Some(next) => {
                        index += 1;
                        (rest, Some(next.as_str()))
                    }
                    None => (rest, None),
                },
            };
            match (name, value) {
                ("csrf_token", Some(value)) if value != MASKED => csrf = Secret::new(value),
                (
                    "extension_server_port" | "port" | "https_server_port" | "server_port",
                    Some(value),
                ) => {
                    add(&mut ports, value.trim().parse().unwrap_or(0));
                }
                _ => {}
            }
        }
        index += 1;
    }
    for port in listening {
        add(&mut ports, *port);
    }
    let csrf = csrf?;
    (!ports.is_empty()).then_some(Server { pid, ports, csrf })
}

pub fn netstat_ports(listing: &str, pid: u32) -> Vec<u16> {
    let wanted = pid.to_string();
    let mut ports = Vec::new();
    for line in listing.lines() {
        let columns: Vec<&str> = line.split_whitespace().collect();
        if columns.len() < 4
            || !columns[0].eq_ignore_ascii_case("tcp")
            || columns.last() != Some(&wanted.as_str())
            || !columns[2].ends_with(":0")
        {
            continue;
        }
        let Some((host, port)) = columns[1].rsplit_once(':') else {
            continue;
        };
        if matches!(host, "127.0.0.1" | "0.0.0.0" | "[::1]" | "[::]") {
            add(&mut ports, port.parse().unwrap_or(0));
        }
    }
    ports
}

pub fn lsof_ports(listing: &str) -> Vec<u16> {
    let mut ports = Vec::new();
    for line in listing.lines() {
        let Some((host, port)) = line
            .strip_prefix('n')
            .and_then(|address| address.rsplit_once(':'))
        else {
            continue;
        };
        if matches!(host, "127.0.0.1" | "*" | "[::1]") {
            add(&mut ports, port.trim().parse().unwrap_or(0));
        }
    }
    ports
}

async fn listening(host: &Host, facts: &Facts, pid: u32) -> Vec<u16> {
    let (program, args) = if facts.mac {
        let args = [
            "-nP",
            "-a",
            "-p",
            &pid.to_string(),
            "-iTCP",
            "-sTCP:LISTEN",
            "-Fn",
        ]
        .map(str::to_owned);
        ("/usr/sbin/lsof", args.to_vec())
    } else {
        ("netstat", ["-ano", "-p", "tcp"].map(str::to_owned).to_vec())
    };
    let run = Run {
        program: program.to_owned(),
        args,
        timeout_ms: Some(10_000),
        ..Run::default()
    };
    let printed = host
        .run(run)
        .await
        .map(|output| output.stdout)
        .unwrap_or_default();
    if facts.mac {
        lsof_ports(&printed)
    } else {
        netstat_ports(&printed, pid)
    }
}

pub async fn discover(host: &Host, facts: &Facts, gemini: &str) -> Vec<Server> {
    let processes = host
        .process
        .list(Caller::default(), ())
        .await
        .unwrap_or_default();
    let live: Vec<u32> = processes
        .iter()
        .filter(|entry| entry.name.to_ascii_lowercase().contains("language_server"))
        .map(|entry| entry.pid)
        .collect();
    if live.is_empty() {
        return Vec::new();
    }
    let mut files = Vec::new();
    for name in DAEMON_DIRS {
        let folder = join(gemini, &format!("{name}/daemon"));
        let listed = host.list(&folder).await.into_iter();
        files.extend(
            listed
                .filter(|entry| entry.kind == Kind::File && entry.name.ends_with(".json"))
                .map(|entry| (entry.modified_ms, join(&folder, &entry.name))),
        );
    }
    files.sort_by(|a, b| b.cmp(a));
    let mut found: Vec<Server> = Vec::new();
    for (_, path) in files {
        let Some(server) = host
            .text(&path, FILE_LIMIT)
            .await
            .and_then(|text| daemon(&text))
        else {
            continue;
        };
        if live.contains(&server.pid) && !found.iter().any(|known| known.pid == server.pid) {
            found.push(server);
        }
    }
    for pid in live {
        if found.iter().any(|known| known.pid == pid) {
            continue;
        }
        let Ok(info) = host.process.info(Caller::default(), Pid { pid }).await else {
            continue;
        };
        let ports = listening(host, facts, pid).await;
        found.extend(from_args(pid, &info.args, &ports));
    }
    found
}

enum Reply {
    Body(Value),
    Silent,
    Refused,
}

async fn call(host: &Host, port: u16, csrf: &Secret, method: &str) -> Reply {
    let url =
        format!("http://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/{method}");
    let headers = vec![
        ("Connect-Protocol-Version".to_owned(), "1".to_owned()),
        csrf.header("x-codeium-csrf-token", ""),
    ];
    let body = json!({ "metadata": { "ideName": "antigravity", "extensionName": "antigravity", "ideVersion": "unknown", "locale": "en" } });
    match http::send(
        &*host.net,
        http::post(url, headers, body.to_string(), TIMEOUT_MS),
    )
    .await
    {
        None => Reply::Silent,
        Some(answer) if answer.ok() => {
            Reply::Body(serde_json::from_str(&answer.body).unwrap_or(Value::Null))
        }
        Some(_) => Reply::Refused,
    }
}

pub struct Unknown;

pub async fn query(
    host: &Host,
    server: &Server,
    port: u16,
    now: i64,
) -> Result<Option<Usage>, Unknown> {
    let mut summary = match call(host, port, &server.csrf, "RetrieveUserQuotaSummary").await {
        Reply::Body(body) => parse::summary(&body, now),
        Reply::Silent => return Ok(None),
        Reply::Refused => None,
    };
    if let Reply::Body(status) = call(host, port, &server.csrf, "GetUserStatus").await {
        let found = summary.take().or_else(|| parse::user_status(&status, now));
        if let Some(found) = found {
            return Ok(Some(Usage {
                plan: parse::plan(&status),
                ..found
            }));
        }
    } else if summary.is_some() {
        return Ok(summary);
    }
    if let Reply::Body(body) = call(host, port, &server.csrf, "GetCommandModelConfigs").await
        && let Some(found) = parse::model_configs(&body, now)
    {
        return Ok(Some(found));
    }
    Err(Unknown)
}
