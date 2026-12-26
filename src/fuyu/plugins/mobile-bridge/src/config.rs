use std::collections::BTreeMap;

use fuyu_plugin::Env;
use serde_json::{Value, json};

use crate::address::is_relay_url;
use crate::wire::cut;

pub const DEFAULT_PORT: u16 = 47821;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub lan: bool,
    pub discoverable: bool,
    pub port: u16,
    pub relay: Option<String>,
    pub relay_wanted: bool,
    pub keep_awake: bool,
    pub name: String,
}

impl Config {
    pub fn read(env: &Env, host: &str) -> Config {
        let port: f64 = env.setting("port");
        let url: String = env.setting("relayUrl");
        let relay_wanted = env.setting::<bool>("relay");
        let named: String = env.setting("desktopName");
        let host = host.strip_suffix(".local").unwrap_or(host);
        let name = [named.trim(), host].into_iter().find(|name| !name.is_empty()).unwrap_or("Fuyu");
        Config {
            enabled: env.setting("enabled"),
            lan: env.setting("lan"),
            discoverable: env.setting("discoverable"),
            port: if (1024.0..=65535.0).contains(&port) && port.fract() == 0.0 { port as u16 } else { DEFAULT_PORT },
            relay: Some(url.trim().to_owned()).filter(|url| relay_wanted && is_relay_url(url)),
            relay_wanted,
            keep_awake: env.setting("keepAwake"),
            name: cut(name, 64),
        }
    }
}

pub fn carried(text: &str) -> BTreeMap<String, Value> {
    let Ok(Value::Object(old)) = serde_json::from_str::<Value>(text) else {
        return BTreeMap::from([("enabled".to_owned(), json!(false)), ("keepAwake".to_owned(), json!(false))]);
    };
    let version = old.get("configVersion").and_then(Value::as_f64).unwrap_or_default();
    let mut found = BTreeMap::new();
    for key in ["enabled", "keepAwake"] {
        let fallback = if version > 0.0 { None } else { Some(false) };
        if let Some(on) = old.get(key).and_then(Value::as_bool).or(fallback) {
            found.insert(key.to_owned(), json!(on));
        }
    }
    if let Some(on) = old.get("lan").and_then(Value::as_bool) {
        found.insert("lan".to_owned(), json!(on));
    }
    if version >= 2.0 && let Some(on) = old.get("discoverable").and_then(Value::as_bool) {
        found.insert("discoverable".to_owned(), json!(on));
    }
    if let Some(port) = old.get("port").and_then(Value::as_u64).filter(|port| (1024..=65535).contains(port)) {
        found.insert("port".to_owned(), json!(port));
    }
    if let Some(url) = old.get("relayUrl").and_then(Value::as_str).map(str::trim).filter(|url| is_relay_url(url)) {
        found.insert("relayUrl".to_owned(), json!(url));
        found.insert("relay".to_owned(), json!(old.get("relayMode").and_then(Value::as_str) == Some("custom")));
    }
    if let Some(name) = old.get("desktopName").and_then(Value::as_str).map(str::trim).filter(|name| !name.is_empty()) {
        found.insert("desktopName".to_owned(), json!(cut(name, 64)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_keep_what_the_user_had() {
        let new = carried(
            r#"{"configVersion":2,"enabled":true,"port":50000,"lan":false,"discoverable":true,"relayMode":"custom","relayUrl":"wss://relay.example/ws","keepAwake":true,"desktopName":" Desk "}"#,
        );
        let wanted = json!({"enabled":true,"port":50000,"lan":false,"discoverable":true,"relay":true,"relayUrl":"wss://relay.example/ws","keepAwake":true,"desktopName":"Desk"});
        assert_eq!(json!(new), wanted);
    }

    #[test]
    fn settings_from_before_versions_stay_off_unless_they_were_on() {
        let old = carried(r#"{"port":80,"discoverable":true,"relayUrl":"https://x"}"#);
        assert_eq!(json!(old), json!({"enabled":false,"keepAwake":false}));
        assert_eq!(json!(carried("{")), json!({"enabled":false,"keepAwake":false}));
        let first = carried(r#"{"configVersion":1,"discoverable":true}"#);
        assert_eq!(json!(first), json!({}));
    }
}
