use std::sync::Arc;

use crate::runtime::KernelHooks;
use reqwest::Url;
use serde::Serialize;
use std::time::Duration;

use super::provider::{completions_url, find_provider, is_loopback_url, parse_completion, resolve_model, Provider};
use super::{address, stream};
use fuyu_base::user_error::UserError;

pub type Pieces<'a> = &'a (dyn Fn(String) -> bool + Send + Sync);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct Translated {
    pub text: String,
    pub engine: &'static str,
}

pub fn resolve_secret(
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

pub fn check_key_origin(hooks: &dyn KernelHooks, provider: &Provider, endpoint: &Url, has_secret: bool) -> Result<(), UserError> {
    if provider.id != "custom" || !has_secret {
        return Ok(());
    }
    let origin = endpoint.origin().ascii_serialization();
    let approved = hooks.translation_key_origins()?;
    if approved.is_empty() {
        return hooks.approve_translation_key_origin(&origin);
    }
    if is_loopback_url(endpoint) || approved.contains(&origin) {
        return Ok(());
    }
    let name = provider.name;
    Err(UserError::new("translation.keyAddressChanged", format!("The address of {name} changed to {origin} since its API key was saved. Enter the key again in Settings > AI services.")).arg("service", name).arg("origin", origin))
}

pub struct Target {
    pub provider: &'static Provider,
    pub endpoint: Url,
    pub model: String,
    pub secret: Option<String>,
    pub reasoning_effort: Option<String>,
}

pub fn normalize_reasoning_effort(raw: Option<&str>) -> Option<String> {
    match raw.map(str::trim) {
        Some(value @ ("none" | "low" | "medium" | "high")) => Some(value.to_owned()),
        _ => None,
    }
}

pub fn target(hooks: &dyn KernelHooks, provider: Option<&str>, base_url: Option<&str>, model: Option<&str>, reasoning_effort: Option<&str>) -> Result<Target, UserError> {
    let target = target_with(provider, base_url, model, reasoning_effort, |provider| hooks.translation_secret(provider.id), || hooks.translation_address())?;
    check_key_origin(hooks, target.provider, &target.endpoint, target.secret.is_some())?;
    Ok(target)
}

pub async fn target_async(
    hooks: &Arc<dyn KernelHooks>,
    provider: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
    reasoning_effort: Option<&str>,
) -> Result<Target, UserError> {
    let hooks = Arc::clone(hooks);
    let provider = provider.map(str::to_owned);
    let base_url = base_url.map(str::to_owned);
    let model = model.map(str::to_owned);
    let reasoning_effort = reasoning_effort.map(str::to_owned);
    tokio::task::spawn_blocking(move || {
        target(hooks.as_ref(), provider.as_deref(), base_url.as_deref(), model.as_deref(), reasoning_effort.as_deref())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub fn target_with(
    provider: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
    reasoning_effort: Option<&str>,
    read: impl FnOnce(&Provider) -> Result<Option<String>, UserError>,
    stored_address: impl FnOnce() -> Result<Option<String>, UserError>,
) -> Result<Target, UserError> {
    let provider = find_provider(provider)?;
    let base_url = address::stored_or(provider, base_url, stored_address)?;
    let endpoint = completions_url(provider, base_url.as_deref())?;
    let model = resolve_model(provider, model)?;
    let secret = resolve_secret(provider, &endpoint, read)?;
    Ok(Target { provider, endpoint, model, secret, reasoning_effort: normalize_reasoning_effort(reasoning_effort) })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Whole,
    Conversation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub connect: Duration,
    pub silence: Option<Duration>,
    pub total: Duration,
}

impl Wait {
    pub fn limits(self, streams: bool, local: bool) -> Limits {
        Limits {
            connect: Duration::from_secs(10),
            silence: streams.then(|| Duration::from_secs(if local { 120 } else { 30 })),
            total: Duration::from_secs(match self {
                Self::Whole => 120,
                Self::Conversation => 300,
            }),
        }
    }
}

impl Limits {
    fn client(self) -> reqwest::ClientBuilder {
        let client = reqwest::Client::builder().connect_timeout(self.connect).timeout(self.total);
        match self.silence {
            Some(silence) => client.read_timeout(silence),
            None => client,
        }
    }
}

pub fn instruction_and_text(instruction: &str, text: &str) -> serde_json::Value {
    serde_json::json!([
        {"role":"system","content":instruction},
        {"role":"user","content":text}
    ])
}

#[expect(clippy::too_many_arguments, reason = "parameters map directly from the IPC and host entry points")]
pub async fn complete(
    hooks: &Arc<dyn KernelHooks>,
    instruction: &str,
    text: &str,
    provider: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
    reasoning_effort: Option<&str>,
    on_chunk: Option<Pieces<'_>>,
) -> Result<Translated, UserError> {
    let target = target_async(hooks, provider, base_url, model, reasoning_effort).await?;
    request(hooks.as_ref(), &target, instruction_and_text(instruction, text), Wait::Whole, on_chunk).await
}

pub async fn request(hooks: &dyn KernelHooks, target: &Target, messages: serde_json::Value, wait: Wait, on_chunk: Option<Pieces<'_>>) -> Result<Translated, UserError> {
    let provider = target.provider;
    let name = provider.name;
    let local = is_loopback_url(&target.endpoint);
    let mut client = wait.limits(on_chunk.is_some(), local).client();
    if local {
        client = client.no_proxy();
    } else {
        client = hooks.apply_proxy(client)?;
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

#[cfg(test)]
mod tests {
    use super::{check_key_origin, find_provider};
    use crate::runtime::KernelHooks;
    use fuyu_base::user_error::UserError;
    use reqwest::Url;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Origins(Mutex<Vec<String>>);

    impl KernelHooks for Origins {
        fn translation_key_origins(&self) -> Result<Vec<String>, UserError> {
            Ok(self.0.lock().unwrap().clone())
        }

        fn approve_translation_key_origin(&self, origin: &str) -> Result<(), UserError> {
            self.0.lock().unwrap().push(origin.to_owned());
            Ok(())
        }
    }

    #[test]
    fn a_custom_key_only_goes_to_the_address_it_was_saved_for() {
        let hooks = Origins::default();
        let custom = find_provider(Some("custom")).unwrap();
        let url = |raw: &str| Url::parse(raw).unwrap();
        check_key_origin(&hooks, custom, &url("https://api.example.com/v1/chat/completions"), true).unwrap();
        assert_eq!(*hooks.0.lock().unwrap(), vec!["https://api.example.com".to_string()], "a key saved before this check binds to the first address it is used with");
        check_key_origin(&hooks, custom, &url("https://api.example.com/v2/models"), true).unwrap();
        let moved = check_key_origin(&hooks, custom, &url("https://other.example.net/v1/chat/completions"), true).unwrap_err();
        assert_eq!(moved.code(), "translation.keyAddressChanged");
        assert_eq!(check_key_origin(&hooks, custom, &url("https://api.example.com:8443/v1"), true).unwrap_err().code(), "translation.keyAddressChanged");
        check_key_origin(&hooks, custom, &url("http://localhost:11434/v1/chat/completions"), true).unwrap();
        check_key_origin(&hooks, custom, &url("https://other.example.net/v1"), false).unwrap();
        check_key_origin(&hooks, find_provider(Some("deepseek")).unwrap(), &url("https://api.deepseek.com/chat/completions"), true).unwrap();
        assert_eq!(hooks.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_key_first_used_on_this_computer_does_not_follow_the_address_elsewhere() {
        let hooks = Origins::default();
        let custom = find_provider(Some("custom")).unwrap();
        let url = |raw: &str| Url::parse(raw).unwrap();
        check_key_origin(&hooks, custom, &url("http://127.0.0.1:8080/v1/chat/completions"), true).unwrap();
        assert_eq!(check_key_origin(&hooks, custom, &url("https://other.example.net/v1"), true).unwrap_err().code(), "translation.keyAddressChanged");
        check_key_origin(&hooks, custom, &url("http://localhost:11434/v1"), true).unwrap();
        assert_eq!(*hooks.0.lock().unwrap(), vec!["http://127.0.0.1:8080".to_string()]);
    }
}
