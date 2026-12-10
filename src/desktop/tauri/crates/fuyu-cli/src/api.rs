use crate::config::{self, LocalApi};
use crate::http::{self, Failure, Response};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    Write,
    Notify,
    ClipboardRead,
    Activities,
}

impl Needs {
    fn hint(self) -> &'static str {
        match self {
            Needs::Nothing => "",
            Needs::Write => " Turn on \"Allow changes to todos, notes and agent status\" in Fuyu > Settings > Local API.",
            Needs::Notify => " Turn on \"Allow messages\" in Fuyu > Settings > Local API.",
            Needs::ClipboardRead => " Turn on \"Allow the local API to read history\" in Fuyu > Settings > Clipboard.",
            Needs::Activities => " Turn on \"Allow live activities\" in Fuyu > Settings > Local API.",
        }
    }
}

pub struct Client {
    pub config_path: PathBuf,
}

impl Client {
    pub fn new(config_path: PathBuf) -> Self {
        Self { config_path }
    }

    pub fn call(&self, method: &str, path: &str, body: Option<&Value>, needs: Needs) -> Result<Value, String> {
        self.call_with(method, path, body, needs, DEFAULT_TIMEOUT)
    }

    pub fn call_with(&self, method: &str, path: &str, body: Option<&Value>, needs: Needs, timeout: Duration) -> Result<Value, String> {
        let config = config::load(&self.config_path)?;
        let text = body.map(Value::to_string);
        let reply = http::request(config.port, &config.token, method, path, text.as_deref(), timeout);
        interpret(&config, reply, needs)
    }
}

pub fn interpret(config: &LocalApi, reply: Result<Response, Failure>, needs: Needs) -> Result<Value, String> {
    let response = match reply {
        Ok(response) => response,
        Err(Failure::Unreachable(reason)) if config.enabled => {
            return Err(format!("Could not reach Fuyu at 127.0.0.1:{} ({reason}). Is Fuyu running?", config.port));
        }
        Err(Failure::Unreachable(_)) => {
            return Err("Fuyu's local API is switched off. Turn it on in Fuyu > Settings > Local API, then try again.".to_string());
        }
        Err(Failure::Broken(reason)) => return Err(format!("Fuyu did not answer properly ({reason}).")),
    };
    let answer: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let error = answer.get("error").and_then(Value::as_str).map(str::to_string);
    if (200..300).contains(&response.status) && answer.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(answer.get("data").cloned().unwrap_or(Value::Null));
    }
    let detail = error.unwrap_or_else(|| format!("HTTP {}", response.status));
    Err(match response.status {
        400 => format!("Fuyu did not accept the request: {detail}"),
        404 => format!("Fuyu could not find it: {detail}"),
        409 => format!("Fuyu refused: {detail}"),
        401 => "Fuyu rejected the access token in local-api.json. If the token was just regenerated, try again; otherwise switch the local API off and on in Fuyu > Settings > Local API.".to_string(),
        403 => format!("Fuyu refused: {detail}{}", needs.hint()),
        429 => format!("Fuyu is limiting requests: {detail} Wait a minute and try again."),
        503 => format!("Fuyu can't do this right now: {detail} Switch the feature on in Fuyu > Settings > Plugins."),
        504 => format!("Fuyu did not answer in time: {detail}"),
        status => format!("Fuyu answered HTTP {status}: {detail}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(enabled: bool) -> LocalApi {
        LocalApi { enabled, allow_write: false, allow_notify: false, port: 39271, token: "t".into() }
    }

    fn reply(status: u16, body: &str) -> Result<Response, Failure> {
        Ok(Response { status, body: body.into() })
    }

    #[test]
    fn success_returns_data() {
        let data = interpret(&config(true), reply(200, r#"{"ok":true,"data":{"shown":true}}"#), Needs::Notify).unwrap();
        assert_eq!(data, serde_json::json!({ "shown": true }));
    }

    #[test]
    fn errors_are_spelled_out() {
        let off = interpret(&config(false), Err(Failure::Unreachable("refused".into())), Needs::Nothing).unwrap_err();
        assert!(off.contains("switched off"));
        let down = interpret(&config(true), Err(Failure::Unreachable("refused".into())), Needs::Nothing).unwrap_err();
        assert!(down.contains("Is Fuyu running?"));
        let refused = interpret(&config(true), reply(403, r#"{"ok":false,"error":"Messages from the local API are turned off in Fuyu settings."}"#), Needs::Notify).unwrap_err();
        assert!(refused.starts_with("Fuyu refused: Messages from the local API"));
        assert!(refused.contains("Allow messages"));
        let switched = interpret(&config(true), reply(503, r#"{"ok":false,"error":"Todos are switched off in Fuyu."}"#), Needs::Write).unwrap_err();
        assert!(switched.contains("Todos are switched off"));
        assert!(interpret(&config(true), reply(401, "{}"), Needs::Nothing).unwrap_err().contains("access token"));
        assert!(interpret(&config(true), reply(200, "not json"), Needs::Nothing).is_err());
    }
}
