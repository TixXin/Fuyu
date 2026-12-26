use fuyu_contracts_ai::codes;
use serde_json::Value;

use crate::choices::Choices;
use crate::keys;
use crate::providers::{MAX_MODEL, Provider};
use crate::refusal::said;
use crate::talk::{Host, get};
use crate::trouble::Trouble;

const MAX_LISTED: usize = 300;
const MAX_LOCAL: usize = 100;
const LIST_MS: u32 = 15_000;
const CONNECT_MS: u32 = 10_000;
const PROBE_MS: u32 = 900;

pub async fn list(host: &Host, provider: &Provider, choices: &Choices) -> Result<Vec<String>, Trouble> {
    let address = provider.address(&choices.custom_base_url).map_err(Trouble::new)?;
    let key = keys::for_address(&*host.secrets, provider, &address).await?;
    let listed = async {
        let body = get(host, address.models(), key.as_ref(), CONNECT_MS, LIST_MS).await?;
        let answer: Value = serde_json::from_str(&body).map_err(|_| Trouble::new(codes::UNREADABLE))?;
        said(&answer).map_or_else(|| Ok(names(&answer)), Err)
    };
    match listed.await {
        Err(trouble) => Err(keys::clean(&*host.secrets, key.as_ref(), trouble).await),
        listed => listed,
    }
}

pub fn names(answer: &Value) -> Vec<String> {
    let listed = answer["data"].as_array().or_else(|| answer["models"].as_array()).or_else(|| answer.as_array());
    let mut names: Vec<String> = Vec::new();
    for entry in listed.into_iter().flatten() {
        let name = entry.as_str().or_else(|| entry["id"].as_str()).or_else(|| entry["name"].as_str()).unwrap_or_default().trim();
        if !name.is_empty() && name.chars().count() <= MAX_MODEL {
            names.push(name.to_owned());
        }
    }
    names.sort_by_cached_key(|name| (name.to_ascii_lowercase(), name.clone()));
    names.dedup();
    names.truncate(MAX_LISTED);
    names
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: &'static str,
    pub port: u16,
    path: &'static str,
    list: &'static str,
    field: &'static str,
}

pub const SERVERS: [Server; 2] = [
    Server { name: "Ollama", port: 11434, path: "/api/tags", list: "models", field: "name" },
    Server { name: "LM Studio", port: 1234, path: "/v1/models", list: "data", field: "id" },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub server: &'static str,
    pub base_url: String,
    pub models: Vec<String>,
}

pub async fn probe(host: &Host, server: Server) -> Option<Found> {
    let origin = format!("http://127.0.0.1:{}", server.port);
    let body = get(host, format!("{origin}{}", server.path), None, PROBE_MS, PROBE_MS).await.ok()?;
    let answer: Value = serde_json::from_str(&body).ok()?;
    Some(Found { server: server.name, base_url: format!("{origin}/v1"), models: local_names(server, &answer) })
}

pub fn local_names(server: Server, answer: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for entry in answer[server.list].as_array().into_iter().flatten() {
        let name = entry[server.field].as_str().unwrap_or_default().trim();
        let fits = !name.is_empty() && name.chars().count() <= MAX_MODEL && !name.to_ascii_lowercase().contains("embed");
        if fits && !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
        if names.len() == MAX_LOCAL {
            break;
        }
    }
    names
}
