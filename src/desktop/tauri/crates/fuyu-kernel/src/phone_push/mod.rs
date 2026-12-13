pub mod commands;

use std::time::Duration;

use fuyu_base::user_error::UserError;
use serde_json::{json, Value};

pub const CREDENTIAL_SERVICE: &str = "com.tixxin.fuyu.bark";
const DEFAULT_SERVER: &str = "https://api.day.app";
const MAX_FIELD_CHARS: usize = 300;

pub trait BarkVault: Send + Sync {
    fn read(&self) -> Result<Option<String>, UserError>;
    fn write(&self, key: &str) -> Result<(), UserError>;
    fn delete(&self) -> Result<(), UserError>;
}

pub struct SystemBarkVault {
    pub service: String,
}

impl SystemBarkVault {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
}

impl Default for SystemBarkVault {
    fn default() -> Self {
        Self::new(CREDENTIAL_SERVICE)
    }
}

impl BarkVault for SystemBarkVault {
    fn read(&self) -> Result<Option<String>, UserError> {
        read_bark_key(&self.service)
    }

    fn write(&self, key: &str) -> Result<(), UserError> {
        save_bark_key_in(&self.service, key)
    }

    fn delete(&self) -> Result<(), UserError> {
        delete_bark_key_in(&self.service)
    }
}

#[cfg(not(test))]
mod secret_store {
    use fuyu_base::user_error::{credential, UserError};
    use keyring::{Entry, Error as KeyringError};

    const CREDENTIAL_USER: &str = "device-key";

    fn entry(service: &str) -> Result<Entry, UserError> {
        Entry::new(service, CREDENTIAL_USER).map_err(credential::open)
    }

    pub(super) fn read(service: &str) -> Result<Option<String>, UserError> {
        match entry(service)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(credential::read(error)),
        }
    }

    pub(super) fn write(service: &str, key: &str) -> Result<(), UserError> {
        entry(service)?.set_password(key).map_err(credential::save)
    }

    pub(super) fn delete(service: &str) -> Result<(), UserError> {
        match entry(service)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(credential::delete(error)),
        }
    }
}

#[cfg(test)]
mod secret_store {
    use std::sync::{Mutex, PoisonError};

    use fuyu_base::user_error::UserError;

    static STORED: Mutex<Option<String>> = Mutex::new(None);

    pub(super) fn read(_service: &str) -> Result<Option<String>, UserError> {
        Ok(STORED.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    pub(super) fn write(_service: &str, key: &str) -> Result<(), UserError> {
        *STORED.lock().unwrap_or_else(PoisonError::into_inner) = Some(key.to_owned());
        Ok(())
    }

    pub(super) fn delete(_service: &str) -> Result<(), UserError> {
        *STORED.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}

pub fn push_url(server: &str) -> Result<reqwest::Url, UserError> {
    let server = server.trim().trim_end_matches('/');
    let server = if server.is_empty() { DEFAULT_SERVER } else { server };
    let url = reqwest::Url::parse(&format!("{server}/push"))
        .map_err(|_| UserError::new("bark.server", "The Bark server address is not valid."))?;
    if !matches!(url.scheme(), "https" | "http") || url.host_str().is_none() {
        return Err(UserError::new("bark.scheme", "The Bark server address must start with https:// or http://."));
    }
    Ok(url)
}

pub fn push_body(key: &str, title: &str, body: &str, group: &str) -> Value {
    let cut = |text: &str| text.chars().take(MAX_FIELD_CHARS).collect::<String>();
    json!({ "device_key": key, "title": cut(title), "body": cut(body), "group": cut(group) })
}

pub fn normalize_key(input: &str) -> Option<String> {
    let input = input.trim();
    let candidate = match input.split_once("://") {
        Some((_, rest)) => rest.split('/').nth(1).unwrap_or_default(),
        None => input,
    };
    let key = candidate.trim();
    (!key.is_empty() && key.len() <= 128 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .then(|| key.to_string())
}

pub fn read_bark_key(service: &str) -> Result<Option<String>, UserError> {
    secret_store::read(service)
}

pub fn has_bark_key_in(service: &str) -> Result<bool, UserError> {
    Ok(secret_store::read(service)?.is_some())
}

pub fn validate_bark_key(key: &str) -> Result<String, UserError> {
    normalize_key(key).ok_or_else(|| {
        UserError::new(
            "bark.key",
            "That does not look like a Bark device key: copy the push URL in Bark, or the letters and digits in it.",
        )
    })
}

pub fn save_bark_key_in(service: &str, key: &str) -> Result<(), UserError> {
    let key = validate_bark_key(key)?;
    secret_store::write(service, &key)
}

pub fn delete_bark_key_in(service: &str) -> Result<(), UserError> {
    secret_store::delete(service)
}

pub async fn send_bark_push_with_key(
    key: Option<String>,
    server: &str,
    title: &str,
    body: &str,
    group: &str,
    user_agent: &str,
    apply_proxy: impl FnOnce(reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError>,
) -> Result<(), UserError> {
    let key = key.ok_or_else(|| UserError::new("bark.noKey", "No Bark device key yet."))?;
    let url = push_url(server)?;
    let builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(user_agent);
    let client = apply_proxy(builder)?
        .build()
        .map_err(|error| UserError::new("http.client", "Could not set up the connection.").detail(error))?;
    let response = client
        .post(url)
        .json(&push_body(&key, title, body, group))
        .send()
        .await
        .map_err(|error| UserError::new("bark.unreachable", "Could not reach the Bark server.").detail(error))?;
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(());
    }
    let reply: Value = response.json().await.unwrap_or(Value::Null);
    let message = reply["message"].as_str().unwrap_or_default();
    Err(match status {
        400 if message.contains("device") => UserError::new("bark.unknownKey", "Bark does not know this device key; copy it again."),
        _ => UserError::new("bark.status", format!("Bark answered {status}.")).arg("status", status).detail(message),
    })
}

pub fn user_idle_seconds() -> Option<u32> {
    fuyu_platform::platform::session::idle_seconds()
}

pub fn session_locked() -> bool {
    fuyu_platform::platform::session::is_locked()
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use super::*;

    fn block_on_ready<F: Future>(future: F) -> F::Output {
        let mut pinned = pin!(future);
        let mut cx = Context::from_waker(Waker::noop());
        match pinned.as_mut().poll(&mut cx) {
            Poll::Ready(output) => output,
            Poll::Pending => panic!("expected immediate completion"),
        }
    }

    #[test]
    fn server_defaults_to_bark_and_takes_self_hosted_ones() {
        assert_eq!(push_url("").unwrap().as_str(), "https://api.day.app/push");
        assert_eq!(push_url("http://192.168.1.5:8080/ ").unwrap().as_str(), "http://192.168.1.5:8080/push");
        assert_eq!(push_url("ftp://x").unwrap_err().code(), "bark.scheme");
        assert_eq!(push_url("not a url").unwrap_err().code(), "bark.server");
    }

    #[test]
    fn keys_are_taken_bare_or_from_the_apps_url() {
        assert_eq!(normalize_key(" abcDEF123 ").as_deref(), Some("abcDEF123"));
        assert_eq!(normalize_key("https://api.day.app/abcDEF123/这里改成你自己的推送内容").as_deref(), Some("abcDEF123"));
        assert_eq!(normalize_key("https://api.day.app/"), None);
        assert_eq!(normalize_key("has space"), None);
    }

    #[test]
    fn long_text_is_cut_and_the_group_kept() {
        let body = push_body("k", &"标".repeat(500), "b", "fuyu");
        assert_eq!(body["title"].as_str().unwrap().chars().count(), MAX_FIELD_CHARS);
        assert_eq!(body["device_key"], "k");
        assert_eq!(body["group"], "fuyu");
    }

    #[test]
    fn bark_key_commands_roundtrip_and_reject_invalid_input() {
        delete_bark_key_in(CREDENTIAL_SERVICE).unwrap();
        assert!(!has_bark_key_in(CREDENTIAL_SERVICE).unwrap());
        assert_eq!(save_bark_key_in(CREDENTIAL_SERVICE, "has space").unwrap_err().code(), "bark.key");
        assert!(!has_bark_key_in(CREDENTIAL_SERVICE).unwrap());
        save_bark_key_in(CREDENTIAL_SERVICE, "https://api.day.app/abcDEF123/test").unwrap();
        assert!(has_bark_key_in(CREDENTIAL_SERVICE).unwrap());
        assert_eq!(secret_store::read(CREDENTIAL_SERVICE).unwrap().as_deref(), Some("abcDEF123"));
        delete_bark_key_in(CREDENTIAL_SERVICE).unwrap();
        assert!(!has_bark_key_in(CREDENTIAL_SERVICE).unwrap());
        let no_key = block_on_ready(send_bark_push_with_key(
            secret_store::read(CREDENTIAL_SERVICE).unwrap(),
            "",
            "t",
            "b",
            "g",
            "Fuyu/test",
            Ok,
        ));
        assert_eq!(no_key.unwrap_err().code(), "bark.noKey");
    }
}
