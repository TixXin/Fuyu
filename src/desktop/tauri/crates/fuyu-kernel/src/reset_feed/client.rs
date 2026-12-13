use serde_json::{Map, Value};

use crate::runtime::KernelHooks;

const CONFIG_KEY: &str = "proxy";

pub fn build(config: &Map<String, Value>, hooks: &dyn KernelHooks) -> Result<reqwest::Client, String> {
    let builder = reqwest::Client::builder()
        .timeout(super::REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(3));
    let configured_proxy = config
        .get(CONFIG_KEY)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let builder = if let Some(raw_proxy) = configured_proxy {
        let normalized = if raw_proxy.contains("://") {
            raw_proxy
        } else {
            format!("http://{raw_proxy}")
        };
        match reqwest::Url::parse(&normalized)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h"))
            .and_then(|url| reqwest::Proxy::all(url).ok())
        {
            Some(proxy) => builder.proxy(proxy),
            None => hooks.apply_proxy(builder).map_err(|error| error.to_string())?,
        }
    } else {
        hooks.apply_proxy(builder).map_err(|error| error.to_string())?
    };
    builder
        .build()
        .map_err(|error| format!("Could not build HTTP client for reset feed: {error}"))
}
