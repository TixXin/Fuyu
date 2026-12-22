use std::sync::Arc;

use crate::runtime::KernelHooks;
use reqwest::Url;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

use super::provider::{find_provider, is_loopback_url, models_url, Provider};
use super::request::{check_key_origin, resolve_secret};
use super::address;
use fuyu_base::user_error::UserError;

const MAX_MODELS: usize = 300;
const MAX_MODEL_LENGTH: usize = 200;
const LIST_TIMEOUT: Duration = Duration::from_secs(15);

pub struct ModelsTarget {
    provider: &'static Provider,
    endpoint: Url,
    secret: Option<String>,
}

pub fn resolve_target(
    provider: Option<&str>,
    base_url: Option<&str>,
    read: impl FnOnce(&Provider) -> Result<Option<String>, UserError>,
    stored_address: impl FnOnce() -> Result<Option<String>, UserError>,
) -> Result<ModelsTarget, UserError> {
    let provider = find_provider(provider)?;
    let base_url = address::stored_or(provider, base_url, stored_address)?;
    let endpoint = models_url(provider, base_url.as_deref())?;
    let secret = resolve_secret(provider, &endpoint, read)?;
    Ok(ModelsTarget { provider, endpoint, secret })
}

pub async fn list_provider_models(
    hooks: &Arc<dyn KernelHooks>,
    provider: Option<String>,
    base_url: Option<String>,
) -> Result<Vec<String>, UserError> {
    let lookup = Arc::clone(hooks);
    let target = tokio::task::spawn_blocking(move || {
        let target = resolve_target(provider.as_deref(), base_url.as_deref(), |provider| lookup.translation_secret(provider.id), || lookup.translation_address())?;
        check_key_origin(lookup.as_ref(), target.provider, &target.endpoint, target.secret.is_some())?;
        Ok::<_, UserError>(target)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    fetch_models(hooks.as_ref(), &target, LIST_TIMEOUT).await
}

pub async fn fetch_models(hooks: &dyn KernelHooks, target: &ModelsTarget, timeout: Duration) -> Result<Vec<String>, UserError> {
    let name = target.provider.name;
    let mut client = reqwest::Client::builder().timeout(timeout);
    if is_loopback_url(&target.endpoint) {
        client = client.no_proxy();
    } else {
        client = hooks.apply_proxy(client)?;
    }
    let client = client
        .build()
        .map_err(|error| UserError::new("http.client", "Could not set up the connection.").detail(error))?;

    let mut request = client.get(target.endpoint.clone());
    if let Some(secret) = target.secret.as_deref().map(str::trim).filter(|secret| !secret.is_empty()) {
        request = request.bearer_auth(secret);
    }
    let response = request
        .send()
        .await
        .map_err(|error| UserError::new("net.unreachable", format!("Could not reach {name}.")).arg("service", name).detail(error.without_url()))?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(UserError::new(
            "translation.status",
            format!("{name} answered HTTP {status}; check the key, the model name or the quota."),
        )
        .arg("service", name)
        .arg("status", status));
    }
    let listed: Value = response
        .json()
        .await
        .map_err(|error| UserError::new("net.unreadable", format!("Could not read {name}'s answer.")).arg("service", name).detail(error))?;
    Ok(parse_provider_models(&listed))
}

pub fn parse_provider_models(listed: &Value) -> Vec<String> {
    let items = listed
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| listed.get("models").and_then(Value::as_array))
        .or_else(|| listed.as_array());
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for entry in items.into_iter().flatten() {
        let raw = entry
            .as_str()
            .or_else(|| entry.get("id").and_then(Value::as_str))
            .or_else(|| entry.get("name").and_then(Value::as_str));
        let Some(name) = raw.map(str::trim) else { continue };
        if name.is_empty() || name.chars().count() > MAX_MODEL_LENGTH || !seen.insert(name.to_owned()) {
            continue;
        }
        names.push(name.to_owned());
    }
    names.sort_by(|left, right| left.to_ascii_lowercase().cmp(&right.to_ascii_lowercase()).then_with(|| left.cmp(right)));
    names.truncate(MAX_MODELS);
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn serve_once(status: &'static str, body: &'static str) -> (u16, Arc<Mutex<String>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let captured = Arc::new(Mutex::new(String::new()));
        let sink = Arc::clone(&captured);
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut buffer = [0; 2048];
            let read = stream.read(&mut buffer).unwrap_or(0);
            *sink.lock().unwrap() = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let reply = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            let _ = stream.write_all(reply.as_bytes());
        });
        (port, captured)
    }

    #[test]
    fn parses_openai_and_fallback_formats_sorted_and_bounded() {
        let openai = json!({
            "data": [
                { "id": "gpt-4o-mini" },
                { "id": "  deepseek-chat  " },
                { "id": "deepseek-chat" },
                { "id": "" },
                { "id": "m".repeat(MAX_MODEL_LENGTH + 1) },
                { "name": "Qwen/Qwen3-32B" }
            ]
        });
        assert_eq!(parse_provider_models(&openai), ["deepseek-chat", "gpt-4o-mini", "Qwen/Qwen3-32B"]);

        let fallback = json!({ "models": [{ "name": "llama3.2:3b" }, { "id": "gemma3:12b" }] });
        assert_eq!(parse_provider_models(&fallback), ["gemma3:12b", "llama3.2:3b"]);

        let many = json!({ "data": (0..400).map(|i| json!({ "id": format!("m-{i:03}") })).collect::<Vec<_>>() });
        assert_eq!(parse_provider_models(&many).len(), MAX_MODELS);
    }

    #[test]
    fn fetches_models_with_bearer_header_and_maps_http_errors() {
        let (port, req) = serve_once("200 OK", r#"{"data":[{"id":"claude-3-7-sonnet"},{"id":"gpt-4.1"}]}"#);
        let target = resolve_target(
            Some("custom"),
            Some(&format!("http://127.0.0.1:{port}/v1/chat/completions")),
            |_| Ok(Some("sk-test-token".into())),
            || Ok(None),
        )
        .unwrap();
        let models = tokio::runtime::Runtime::new().unwrap().block_on(fetch_models(&crate::runtime::DefaultHooks, &target, Duration::from_secs(5))).unwrap();
        assert_eq!(models, ["claude-3-7-sonnet", "gpt-4.1"]);
        let raw = req.lock().unwrap().to_ascii_lowercase();
        assert!(raw.starts_with("get /v1/models "), "{raw}");
        assert!(raw.contains("authorization: bearer sk-test-token"), "{raw}");

        let (err_port, _) = serve_once("401 Unauthorized", r#"{"error":"bad key"}"#);
        let err_target = resolve_target(Some("custom"), Some(&format!("http://127.0.0.1:{err_port}/v1")), |_| Ok(None), || Ok(None)).unwrap();
        let err = tokio::runtime::Runtime::new().unwrap().block_on(fetch_models(&crate::runtime::DefaultHooks, &err_target, Duration::from_secs(5))).unwrap_err();
        assert_eq!(err.code(), "translation.status");
    }
}
