use fuyu_contracts_ai::usage::Usage;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::Kind;
use fuyu_system_machine::process::Run;
use fuyu_system_net::net::Request;
use serde_json::{Value, json};

use super::parse;
use crate::{
    host::{Facts, Host, Secret, join},
    http,
};

const DAEMON_DIRS: [&str; 3] = ["antigravity", "antigravity-ide", "antigravity-cli"];
const FILE_LIMIT: u64 = 64 * 1024;
const TIMEOUT_MS: u32 = 2_000;

pub struct Server {
    pid: u32,
    port: u16,
    csrf: Secret,
}

impl Server {
    pub fn port(&self) -> u16 {
        self.port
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
        port,
        csrf,
    })
}

pub fn netstat_owns(listing: &str, pid: u32, port: u16) -> bool {
    let (wanted, port) = (pid.to_string(), port.to_string());
    let mut owned = false;
    for line in listing.lines() {
        let columns: Vec<&str> = line.split_whitespace().collect();
        if columns.len() < 4
            || !columns[0].eq_ignore_ascii_case("tcp")
            || !columns[2].ends_with(":0")
        {
            continue;
        }
        let reached = columns[1].rsplit_once(':').is_some_and(|(host, at)| {
            at == port && matches!(host, "127.0.0.1" | "0.0.0.0")
        });
        if reached {
            if columns.last() != Some(&wanted.as_str()) {
                return false;
            }
            owned = true;
        }
    }
    owned
}

pub fn lsof_owns(listing: &str, pid: u32, port: u16) -> bool {
    let (wanted, port) = (pid.to_string(), port.to_string());
    let (mut current, mut owned) = ("", false);
    for line in listing.lines() {
        if let Some(found) = line.strip_prefix('p') {
            current = found.trim();
            continue;
        }
        let reached = line
            .strip_prefix('n')
            .and_then(|address| address.rsplit_once(':'))
            .is_some_and(|(host, at)| at.trim() == port && matches!(host, "127.0.0.1" | "*"));
        if reached {
            if current != wanted {
                return false;
            }
            owned = true;
        }
    }
    owned
}

async fn owns(host: &Host, facts: &Facts, server: &Server) -> bool {
    let (program, args) = if facts.mac {
        let port = format!("-iTCP:{}", server.port);
        let args = ["-nP", &port, "-sTCP:LISTEN", "-Fpn"].map(str::to_owned);
        ("/usr/sbin/lsof".to_owned(), args.to_vec())
    } else {
        let program = facts.var("SystemRoot").map_or_else(
            || "netstat".to_owned(),
            |root| join(root, "System32/netstat.exe"),
        );
        (program, ["-ano", "-p", "tcp"].map(str::to_owned).to_vec())
    };
    let run = Run {
        program,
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
        lsof_owns(&printed, server.pid, server.port)
    } else {
        netstat_owns(&printed, server.pid, server.port)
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
        if live.contains(&server.pid)
            && !found.iter().any(|known| known.pid == server.pid)
            && owns(host, facts, &server).await
        {
            found.push(server);
        }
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
    let request = Request {
        no_redirect: true,
        ..http::post(url, headers, body.to_string(), TIMEOUT_MS)
    };
    match http::send(&*host.net, request).await {
        None => Reply::Silent,
        Some(answer) if answer.ok() => {
            Reply::Body(serde_json::from_str(&answer.body).unwrap_or(Value::Null))
        }
        Some(_) => Reply::Refused,
    }
}

pub struct Unknown;

pub async fn query(host: &Host, server: &Server, now: i64) -> Result<Option<Usage>, Unknown> {
    let port = server.port;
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
