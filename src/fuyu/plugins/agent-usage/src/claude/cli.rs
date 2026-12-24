use std::collections::BTreeMap;

use fuyu_contracts_ai::usage::Problem;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::Kind;
use fuyu_system_machine::process::{Run, Which};
use serde_json::{Value, json};

use super::{api::Limits, desktop};
use crate::host::{Facts, Host, join};

const SETTINGS_FILE: &str = "fuyu-claude-usage-settings.json";
const SETTINGS: &str = r#"{"disableAllHooks":true}"#;
const REQUEST_ID: &str = "fuyu-usage";
const SEARCH_DEPTH: usize = 5;
const TIMEOUT_MS: u64 = 40_000;
const SESSION_ENV: [&str; 5] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SSE_PORT",
];

async fn found_on_path(host: &Host) -> Option<String> {
    let asked = Which {
        name: "claude".to_owned(),
    };
    host.process
        .which(Caller::default(), asked)
        .await
        .ok()
        .flatten()
}

fn version(name: &str) -> Option<Vec<u64>> {
    let parts = name
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    (parts.len() >= 2).then_some(parts)
}

async fn binary_in(host: &Host, root: String, name: &str) -> Option<String> {
    let mut level = vec![root];
    for _ in 0..=SEARCH_DEPTH {
        let mut below = Vec::new();
        for folder in level {
            let mut entries = host.list(&folder).await;
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            if let Some(found) = entries
                .iter()
                .find(|entry| entry.kind == Kind::File && entry.name.eq_ignore_ascii_case(name))
            {
                return Some(join(&folder, &found.name));
            }
            below.extend(
                entries
                    .iter()
                    .filter(|entry| entry.kind == Kind::Dir)
                    .map(|entry| join(&folder, &entry.name)),
            );
        }
        level = below;
    }
    None
}

async fn bundled(host: &Host, facts: &Facts) -> Option<String> {
    let mut versions = Vec::new();
    for dir in desktop::app_dirs(host, facts).await {
        let root = join(&dir, "claude-code");
        for entry in host.list(&root).await {
            if let Some(version) = version(&entry.name) {
                versions.push((version, join(&root, &entry.name)));
            }
        }
    }
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    let name = if facts.mac { "claude" } else { "claude.exe" };
    for (_, folder) in versions {
        if let Some(found) = binary_in(host, folder, name).await {
            return Some(found);
        }
    }
    None
}

fn request() -> String {
    let request = json!({ "type": "control_request", "request_id": REQUEST_ID, "request": { "subtype": "get_usage", "skip_behaviors": true } });
    format!("{request}\n")
}

pub fn answer(line: &str) -> Option<Result<Limits, Problem>> {
    let value = serde_json::from_str::<Value>(line).ok()?;
    let response = &value["response"];
    if value["type"] != "control_response" || response["request_id"] != REQUEST_ID {
        return None;
    }
    if response["subtype"] != "success" {
        return Some(Err(Problem::InvalidResponse));
    }
    let limits = &response["response"]["rate_limits"];
    if !limits.is_object() {
        let signed_out = response["response"]["rate_limits_available"] == false;
        return Some(Err(if signed_out {
            Problem::NoCredentials
        } else {
            Problem::Network
        }));
    }
    Some(super::api::limits(limits).ok_or(Problem::InvalidResponse))
}

pub fn environment(
    facts: &Facts,
    proxy: Option<&str>,
    config_dir: Option<&str>,
) -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = SESSION_ENV
        .iter()
        .map(|name| ((*name).to_owned(), String::new()))
        .collect();
    if let Some(proxy) = proxy.filter(|_| facts.var("HTTPS_PROXY").is_none()) {
        env.insert("HTTPS_PROXY".to_owned(), proxy.to_owned());
    }
    if let Some(folder) = config_dir {
        env.insert("CLAUDE_CONFIG_DIR".to_owned(), folder.to_owned());
    }
    env
}

async fn ask(
    host: &Host,
    facts: &Facts,
    program: String,
    env: BTreeMap<String, String>,
) -> Result<Limits, Problem> {
    let settings = join(&facts.temp, SETTINGS_FILE);
    let written = fuyu_system_data::fs::Put {
        path: settings.clone(),
        content: fuyu_system_base::Content::Text(SETTINGS.to_owned()),
    };
    host.fs
        .write(Caller::default(), written)
        .await
        .map_err(|_| Problem::Network)?;
    let args = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--settings",
    ];
    let run = Run {
        program,
        args: args
            .iter()
            .map(|arg| (*arg).to_owned())
            .chain([settings])
            .collect(),
        cwd: Some(facts.temp.clone()),
        env,
        env_remove: Vec::new(),
        stdin: Some(request()),
        timeout_ms: Some(TIMEOUT_MS),
        max_output: Some(4 * 1024 * 1024),
    };
    let output = host.run(run).await.ok_or(Problem::Network)?;
    output
        .stdout
        .lines()
        .find_map(answer)
        .unwrap_or(Err(Problem::InvalidResponse))
}

pub async fn fetch(
    host: &Host,
    facts: &Facts,
    env: BTreeMap<String, String>,
) -> Option<Result<Limits, Problem>> {
    if facts.temp.is_empty() {
        return None;
    }
    let mut candidates: Vec<String> = found_on_path(host).await.into_iter().collect();
    if let Some(bundled) = bundled(host, facts)
        .await
        .filter(|path| !candidates.contains(path))
    {
        candidates.push(bundled);
    }
    let mut failure = None;
    for program in candidates {
        match ask(host, facts, program, env.clone()).await {
            Ok(limits) => return Some(Ok(limits)),
            Err(problem) if failure != Some(Problem::NoCredentials) => failure = Some(problem),
            Err(_) => {}
        }
    }
    failure.map(Err)
}
