use fuyu_contracts_ai::usage::Usage;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::Kind;
use serde_json::{Value, json};

use super::parse;
use crate::{
    host::{Host, Secret, join},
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

pub async fn discover(host: &Host, gemini: &str) -> Vec<Server> {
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
