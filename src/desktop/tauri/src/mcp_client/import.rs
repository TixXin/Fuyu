use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::{Map, Value};

use super::store::{McpFieldInput, McpServerInput, McpTransport, Store};
use crate::plugin_kernel::secrets::Vault;
use crate::user_error::UserError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) source: &'static str,
    pub(crate) input: McpServerInput,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpImportResult {
    pub added: Vec<String>,
    pub skipped: Vec<String>,
    pub sources: Vec<String>,
}

fn secret_fields(entries: Vec<(String, String)>) -> Vec<McpFieldInput> {
    entries
        .into_iter()
        .map(|(name, value)| {
            let secret = !value.is_empty();
            McpFieldInput { name, value: Some(value), secret }
        })
        .collect()
}

fn json_pairs(value: Option<&Value>) -> Vec<(String, String)> {
    value
        .and_then(Value::as_object)
        .map(|map| map.iter().filter_map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_owned()))).collect())
        .unwrap_or_default()
}

fn json_args(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}

fn from_json_entry(source: &'static str, name: &str, entry: &Map<String, Value>) -> Option<Candidate> {
    let kind = entry.get("type").and_then(Value::as_str).unwrap_or("");
    let command = entry.get("command").and_then(Value::as_str).map(str::to_owned);
    let url = entry.get("url").or_else(|| entry.get("serverUrl")).and_then(Value::as_str).map(str::to_owned);
    let input = if kind == "sse" {
        return None;
    } else if let Some(command) = command.filter(|_| kind.is_empty() || kind == "stdio") {
        McpServerInput {
            id: None,
            name: name.to_owned(),
            enabled: false,
            transport: McpTransport::Stdio,
            command: Some(command),
            args: json_args(entry.get("args")),
            cwd: entry.get("cwd").and_then(Value::as_str).map(str::to_owned),
            env: secret_fields(json_pairs(entry.get("env"))),
            url: None,
            headers: Vec::new(),
        }
    } else {
        let url = url?;
        McpServerInput {
            id: None,
            name: name.to_owned(),
            enabled: false,
            transport: McpTransport::Http,
            command: None,
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            url: Some(url),
            headers: secret_fields(json_pairs(entry.get("headers"))),
        }
    };
    Some(Candidate { source, input })
}

pub(crate) fn parse_json_config(source: &'static str, text: &str) -> (Vec<Candidate>, Vec<String>) {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return (Vec::new(), Vec::new());
    };
    let Some(servers) = root.get("mcpServers").and_then(Value::as_object) else {
        return (Vec::new(), Vec::new());
    };
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    for (name, entry) in servers {
        match entry.as_object().and_then(|entry| from_json_entry(source, name, entry)) {
            Some(candidate) => found.push(candidate),
            None => skipped.push(name.clone()),
        }
    }
    (found, skipped)
}

fn toml_pairs(value: Option<&toml::Value>) -> Vec<(String, String)> {
    value
        .and_then(toml::Value::as_table)
        .map(|table| table.iter().filter_map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_owned()))).collect())
        .unwrap_or_default()
}

pub(crate) fn parse_codex_config(text: &str, env: &dyn Fn(&str) -> Option<String>) -> (Vec<Candidate>, Vec<String>) {
    let Ok(root) = text.parse::<toml::Table>() else {
        return (Vec::new(), Vec::new());
    };
    let Some(servers) = root.get("mcp_servers").and_then(toml::Value::as_table) else {
        return (Vec::new(), Vec::new());
    };
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    for (name, entry) in servers {
        let Some(entry) = entry.as_table() else {
            skipped.push(name.clone());
            continue;
        };
        let command = entry.get("command").and_then(toml::Value::as_str);
        let url = entry.get("url").and_then(toml::Value::as_str);
        let input = if let Some(command) = command {
            McpServerInput {
                id: None,
                name: name.clone(),
                enabled: false,
                transport: McpTransport::Stdio,
                command: Some(command.to_owned()),
                args: entry
                    .get("args")
                    .and_then(toml::Value::as_array)
                    .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect())
                    .unwrap_or_default(),
                cwd: entry.get("cwd").and_then(toml::Value::as_str).map(str::to_owned),
                env: secret_fields(toml_pairs(entry.get("env"))),
                url: None,
                headers: Vec::new(),
            }
        } else if let Some(url) = url {
            let mut headers = toml_pairs(entry.get("http_headers"));
            let bearer = entry.get("bearer_token_env_var").and_then(toml::Value::as_str).and_then(env);
            if let Some(token) = bearer.filter(|token| !token.is_empty()) {
                headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
            }
            McpServerInput {
                id: None,
                name: name.clone(),
                enabled: false,
                transport: McpTransport::Http,
                command: None,
                args: Vec::new(),
                cwd: None,
                env: Vec::new(),
                url: Some(url.to_owned()),
                headers: secret_fields(headers),
            }
        } else {
            skipped.push(name.clone());
            continue;
        };
        found.push(Candidate { source: "codex", input });
    }
    (found, skipped)
}

fn config_paths(home: &Path, codex_home: Option<PathBuf>) -> [(&'static str, PathBuf); 3] {
    [
        ("claude-code", home.join(".claude.json")),
        ("codex", codex_home.unwrap_or_else(|| home.join(".codex")).join("config.toml")),
        ("cursor", home.join(".cursor").join("mcp.json")),
    ]
}

pub(crate) fn collect(home: &Path, codex_home: Option<PathBuf>, env: &dyn Fn(&str) -> Option<String>) -> (Vec<Candidate>, Vec<String>, Vec<String>) {
    let mut candidates = Vec::new();
    let mut skipped = Vec::new();
    let mut sources = Vec::new();
    for (source, path) in config_paths(home, codex_home) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let (found, passed) = if source == "codex" { parse_codex_config(&text, env) } else { parse_json_config(source, &text) };
        if !found.is_empty() || !passed.is_empty() {
            sources.push(source.to_owned());
        }
        candidates.extend(found);
        skipped.extend(passed);
    }
    (candidates, skipped, sources)
}

pub(crate) fn apply(store: &mut Store, vault: &dyn Vault, candidates: Vec<Candidate>, mut skipped: Vec<String>, sources: Vec<String>) -> Result<McpImportResult, UserError> {
    let mut added = Vec::new();
    for Candidate { source, input } in candidates {
        let name = input.name.clone();
        if store.has_same(input.transport, input.command.as_deref(), &input.args, input.url.as_deref()) {
            skipped.push(name);
            continue;
        }
        match store.save_server(vault, input, Some(source.to_owned())) {
            Ok(_) => added.push(name),
            Err(error) if error.code().starts_with("credential.") || error.code() == "file.write" => return Err(error),
            Err(_) => skipped.push(name),
        }
    }
    Ok(McpImportResult { added, skipped, sources })
}
