mod find;
mod http;

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use find::LocalApi as Settings;
use http::{Failure, Reply, Request};

const USUAL_LIMIT: Duration = Duration::from_secs(20);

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
            Self::Nothing => "",
            Self::Write => " Turn on \"Allow changes to todos, notes and agent status\" in Fuyu > Settings > Local API.",
            Self::Notify => " Turn on \"Allow messages\" in Fuyu > Settings > Local API.",
            Self::ClipboardRead => " Turn on \"Allow the local API to read history\" in Fuyu > Settings > Clipboard.",
            Self::Activities => " Turn on \"Allow live activities\" in Fuyu > Settings > Local API.",
        }
    }
}

pub struct LocalApi {
    asked: Option<PathBuf>,
}

impl LocalApi {
    pub fn new(asked: Option<PathBuf>) -> Self {
        Self { asked }
    }

    pub fn call(&self, method: &str, path: &str, body: Option<&Value>, needs: Needs) -> Result<Value, String> {
        self.call_within(USUAL_LIMIT, method, path, body, needs)
    }

    pub fn call_within(&self, limit: Duration, method: &str, path: &str, body: Option<&Value>, needs: Needs) -> Result<Value, String> {
        let settings = find::load(&self.asked.clone().unwrap_or_else(find::find))?;
        let body = body.map(Value::to_string);
        let request = Request { port: settings.port, token: &settings.token, method, path, body: body.as_deref() };
        answered(&settings, request.send(limit), needs)
    }
}

fn answered(settings: &Settings, sent: Result<Reply, Failure>, needs: Needs) -> Result<Value, String> {
    let reply = match sent {
        Ok(reply) => reply,
        Err(Failure::Unreachable(reason)) if settings.enabled => {
            return Err(format!("Could not reach Fuyu at 127.0.0.1:{} ({reason}). Is Fuyu running?", settings.port));
        }
        Err(Failure::Unreachable(_)) => {
            return Err("Fuyu's local API is switched off. Turn it on in Fuyu > Settings > Local API, then try again.".to_owned());
        }
        Err(Failure::Broken(reason)) => return Err(format!("Fuyu did not answer properly ({reason}).")),
    };
    let answer: Value = serde_json::from_str(&reply.body).unwrap_or(Value::Null);
    if (200..300).contains(&reply.status) && answer.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(answer.get("data").cloned().unwrap_or(Value::Null));
    }
    let detail = answer.get("error").and_then(Value::as_str).map_or_else(|| format!("HTTP {}", reply.status), str::to_owned);
    Err(match reply.status {
        400 => format!("Fuyu did not accept the request: {detail}"),
        404 => format!("Fuyu could not find it: {detail}"),
        409 => format!("Fuyu refused: {detail}"),
        401 => "Fuyu rejected the access token in local-api.json. If the token was just regenerated, try again; otherwise switch the local API off and on in Fuyu > Settings > Local API.".to_owned(),
        403 => format!("Fuyu refused: {detail}{}", needs.hint()),
        429 => format!("Fuyu is limiting requests: {detail} Wait a minute and try again."),
        503 => format!("Fuyu can't do this right now: {detail} Switch the feature on in Fuyu > Settings > Plugins."),
        504 => format!("Fuyu did not answer in time: {detail}"),
        status => format!("Fuyu answered HTTP {status}: {detail}"),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn settings(enabled: bool) -> Settings {
        Settings { enabled, allow_write: false, allow_notify: false, port: 39271, token: "t".into() }
    }

    fn said(status: u16, body: &str) -> Result<Reply, Failure> {
        Ok(Reply { status, body: body.into() })
    }

    #[test]
    fn what_came_back_is_handed_on() {
        assert_eq!(answered(&settings(true), said(200, r#"{"ok":true,"data":{"shown":true}}"#), Needs::Notify), Ok(json!({ "shown": true })));
        assert_eq!(answered(&settings(true), said(200, r#"{"ok":true}"#), Needs::Notify), Ok(Value::Null));
    }

    #[test]
    fn what_went_wrong_is_spelled_out() {
        let wrong = |enabled, sent, needs| answered(&settings(enabled), sent, needs).unwrap_err();
        let unreachable = || Err(Failure::Unreachable("refused".into()));
        assert!(wrong(false, unreachable(), Needs::Nothing).contains("switched off"));
        assert!(wrong(true, unreachable(), Needs::Nothing).contains("127.0.0.1:39271 (refused). Is Fuyu running?"));
        let refused = wrong(true, said(403, r#"{"ok":false,"error":"Messages are off."}"#), Needs::Notify);
        assert_eq!(refused, "Fuyu refused: Messages are off. Turn on \"Allow messages\" in Fuyu > Settings > Local API.");
        assert!(wrong(true, said(503, r#"{"ok":false,"error":"Todos are switched off in Fuyu."}"#), Needs::Write).contains("Todos are switched off"));
        assert!(wrong(true, said(401, "{}"), Needs::Nothing).contains("access token"));
        assert_eq!(wrong(true, said(200, "not json"), Needs::Nothing), "Fuyu answered HTTP 200: HTTP 200");
        assert_eq!(wrong(true, said(502, r#"{"ok":false,"error":"the plugin failed"}"#), Needs::Nothing), "Fuyu answered HTTP 502: the plugin failed");
    }
}
