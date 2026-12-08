use reqwest::Url;
use serde::Serialize;
use std::time::Duration;

use super::provider::{completions_url, find_provider, is_loopback_url, parse_completion, resolve_model, Provider};
use super::{address, read_secret, stream};
use crate::user_error::UserError;

pub(super) type Pieces<'a> = &'a (dyn Fn(String) -> bool + Send + Sync);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct Translated {
    pub(super) text: String,
    pub(super) engine: &'static str,
}

pub(super) fn resolve_secret(
    provider: &Provider,
    endpoint: &Url,
    read: impl FnOnce(&Provider) -> Result<Option<String>, UserError>,
) -> Result<Option<String>, UserError> {
    let secret = read(provider)?.and_then(|value| {
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    });
    if secret.is_some() || (provider.id == "custom" && is_loopback_url(endpoint)) {
        return Ok(secret);
    }
    let name = provider.name;
    Err(UserError::new("translation.noKey", format!("Set up the API key for {name} first.")).arg("service", name))
}

pub(super) struct Target {
    pub(super) provider: &'static Provider,
    pub(super) endpoint: Url,
    pub(super) model: String,
    pub(super) secret: Option<String>,
    pub(super) reasoning_effort: Option<String>,
}

pub(super) fn normalize_reasoning_effort(raw: Option<&str>) -> Option<String> {
    match raw.map(str::trim) {
        Some(value @ ("none" | "low" | "medium" | "high")) => Some(value.to_owned()),
        _ => None,
    }
}

pub(super) fn target(provider: Option<&str>, base_url: Option<&str>, model: Option<&str>, reasoning_effort: Option<&str>) -> Result<Target, UserError> {
    target_with(provider, base_url, model, reasoning_effort, read_secret)
}

pub(super) async fn target_async(
    provider: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
    reasoning_effort: Option<&str>,
) -> Result<Target, UserError> {
    let provider = provider.map(str::to_owned);
    let base_url = base_url.map(str::to_owned);
    let model = model.map(str::to_owned);
    let reasoning_effort = reasoning_effort.map(str::to_owned);
    tauri::async_runtime::spawn_blocking(move || {
        target(provider.as_deref(), base_url.as_deref(), model.as_deref(), reasoning_effort.as_deref())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub(super) fn target_with(
    provider: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
    reasoning_effort: Option<&str>,
    read: impl FnOnce(&Provider) -> Result<Option<String>, UserError>,
) -> Result<Target, UserError> {
    let provider = find_provider(provider)?;
    let base_url = address::stored_or(provider, base_url, address::read)?;
    let endpoint = completions_url(provider, base_url.as_deref())?;
    let model = resolve_model(provider, model)?;
    let secret = resolve_secret(provider, &endpoint, read)?;
    Ok(Target { provider, endpoint, model, secret, reasoning_effort: normalize_reasoning_effort(reasoning_effort) })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wait {
    Whole,
    Conversation,
}

impl Wait {
    fn client(self) -> reqwest::ClientBuilder {
        let client = reqwest::Client::builder();
        match self {
            Self::Whole => client.timeout(Duration::from_secs(30)),
            Self::Conversation => client.connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(30)).timeout(Duration::from_secs(300)),
        }
    }
}

pub(super) fn instruction_and_text(instruction: &str, text: &str) -> serde_json::Value {
    serde_json::json!([
        {"role":"system","content":instruction},
        {"role":"user","content":text}
    ])
}

pub(super) async fn complete(
    instruction: &str,
    text: &str,
    provider: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
    reasoning_effort: Option<&str>,
    on_chunk: Option<Pieces<'_>>,
) -> Result<Translated, UserError> {
    let target = target_async(provider, base_url, model, reasoning_effort).await?;
    request(&target, instruction_and_text(instruction, text), Wait::Whole, on_chunk).await
}

pub(super) async fn request(target: &Target, messages: serde_json::Value, wait: Wait, on_chunk: Option<Pieces<'_>>) -> Result<Translated, UserError> {
    let provider = target.provider;
    let name = provider.name;
    let mut client = wait.client();
    if is_loopback_url(&target.endpoint) {
        client = client.no_proxy();
    } else {
        client = crate::system::proxy::apply_reqwest(client)?;
    }
    let client = client
        .build()
        .map_err(|error| UserError::new("http.client", "Could not set up the connection.").detail(error))?;

    let mut builder = client.post(target.endpoint.clone());
    if let Some(secret) = target.secret.as_deref().map(str::trim).filter(|secret| !secret.is_empty()) {
        builder = builder.bearer_auth(secret);
    }
    let mut payload = serde_json::json!({
        "model": target.model,
        "stream": on_chunk.is_some(),
        "messages": messages
    });
    if let Some(effort) = target.reasoning_effort.as_deref() {
        payload["reasoning_effort"] = serde_json::json!(effort);
    }
    let response = builder
        .json(&payload)
        .send()
        .await
        .map_err(|error| UserError::new("net.unreachable", format!("Could not reach {name}.")).arg("service", name).detail(error))?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(UserError::new("translation.status", format!("{name} answered HTTP {status}; check the key, the model name or the quota."))
            .arg("service", name)
            .arg("status", status));
    }
    let streamed = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).is_some_and(|kind| kind.starts_with("text/event-stream"));
    let text = if let (Some(on_chunk), true) = (on_chunk, streamed) {
        stream::read(response, provider, on_chunk).await?
    } else {
        let result: serde_json::Value = response
            .json()
            .await
            .map_err(|error| UserError::new("net.unreadable", format!("Could not read {name}'s answer.")).arg("service", name).detail(error))?;
        parse_completion(provider, &result)?
    };
    Ok(Translated { text, engine: provider.id })
}
