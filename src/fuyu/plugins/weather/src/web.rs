use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_base::pieces::{fields, items};
use fuyu_system_base::timer::Pace;
use serde_json::Value;

use crate::model::{Kind, SourceFailure};
use crate::services::{HttpChunk, HttpRequest, Net, Timer, pace_of};

const TIMEOUT_MS: u32 = 12_000;
const MAX_BODY: usize = 4 << 20;
const AGENT: &str = "FuyuWeather/2.0 (fuyu-desktop)";

#[derive(Default)]
pub struct Stations {
    pub provinces: Vec<(String, String)>,
    pub by_province: Vec<(String, Vec<(String, String)>)>,
}

#[derive(Clone)]
pub struct Web {
    pub net: Arc<dyn Net>,
    pub timer: Arc<dyn Timer>,
    pub stations: Arc<Mutex<Stations>>,
}

pub type Parts<'a> = Vec<(String, &'a str)>;

pub fn bad(what: &str) -> Failure {
    Failure::new(Failure::BAD_RESULT, what)
}

pub fn failure_of(from: &'static str, failure: Failure) -> SourceFailure {
    let (kind, code) = match failure.code.as_str() {
        "unreachable" | Failure::TIMEOUT => (Kind::NoConnection, failure.code),
        "os-permission" | Failure::UNSUPPORTED => (Kind::Blocked, failure.code),
        "http" => (Kind::Source, failure.message),
        _ => (Kind::Source, failure.code),
    };
    SourceFailure { from, kind, code }
}

pub fn number(value: &Value) -> Option<f64> {
    let read = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => serde_json::from_str(text).ok(),
        _ => None,
    };
    read.filter(|number| number.is_finite())
}

pub fn words(value: &Value) -> &str {
    value.as_str().map_or("", str::trim)
}

pub fn encode(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub async fn parts<'a>(text: &'a str, pace: &mut Pace) -> Result<Parts<'a>, Failure> {
    fields(text.trim_start_matches('\u{feff}'), pace).await.ok_or_else(|| bad("the answer is not a JSON object"))
}

pub fn raw<'a>(parts: &Parts<'a>, name: &str) -> &'a str {
    parts.iter().rfind(|(known, _)| known == name).map_or("null", |(_, value)| *value)
}

pub async fn part(parts: &Parts<'_>, name: &str, pace: &mut Pace) -> Value {
    let text = raw(parts, name);
    pace.spend(text.len()).await;
    serde_json::from_str(text).unwrap_or_default()
}

pub async fn list(text: &str, most: usize, pace: &mut Pace) -> Vec<Value> {
    let mut read = Vec::new();
    for item in items(text, pace).await.unwrap_or_default().into_iter().take(most) {
        pace.spend(item.len()).await;
        read.extend(serde_json::from_str::<Value>(item).ok());
    }
    read
}

impl Web {
    pub fn pace(&self) -> Pace {
        pace_of(Arc::clone(&self.timer))
    }

    pub async fn get(&self, url: String, referer: Option<&str>, pace: &mut Pace) -> Result<String, Failure> {
        let mut headers = vec![("Accept".to_owned(), "application/json".to_owned()), ("User-Agent".to_owned(), AGENT.to_owned())];
        headers.extend(referer.map(|from| ("Referer".to_owned(), from.to_owned())));
        let (out, heard) = collect::<HttpChunk>();
        self.net.request(Caller::default(), HttpRequest { url, headers, total_timeout_ms: TIMEOUT_MS }, out).await?;
        let mut body = String::new();
        for chunk in heard.take()? {
            if let Some(status) = chunk.status.filter(|status| status / 100 != 2) {
                return Err(Failure::new("http", format!("HTTP {status}")));
            }
            if body.len() + chunk.text.len() > MAX_BODY {
                return Err(Failure::new(Failure::TOO_LARGE, "the answer is too large"));
            }
            pace.spend(chunk.text.len() / 4).await;
            body.push_str(&chunk.text);
        }
        Ok(body)
    }

    pub fn known<T>(&self, look: impl FnOnce(&mut Stations) -> T) -> T {
        look(&mut self.stations.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
