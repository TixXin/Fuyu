use crate::api::{Client, Needs};
use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

pub const MAX_WAIT_SECS: u64 = 300;
const HTTP_SLACK: Duration = Duration::from_secs(15);
const STATES: [&str; 4] = ["running", "waiting", "success", "failed"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Pressed(String),
    Ended(String),
    TimedOut(String),
}

pub fn check_id(id: &str) -> Result<(), String> {
    let fits = (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if fits {
        Ok(())
    } else {
        Err(format!("activity id \"{id}\" must be 1-64 letters, digits, '-', '_' or '.'"))
    }
}

pub fn check_state(state: &str) -> Result<(), String> {
    if STATES.contains(&state) {
        Ok(())
    } else {
        Err(format!("state must be one of {}", STATES.join(", ")))
    }
}

pub fn parse_progress(text: &str) -> Result<f64, String> {
    let trimmed = text.trim();
    let (number, scale) = match trimmed.strip_suffix('%') {
        Some(percent) => (percent.trim(), 100.0),
        None => (trimmed, 1.0),
    };
    let value = number.parse::<f64>().map_err(|_| format!("progress \"{text}\" is not a number like 0.6 or 60%"))? / scale;
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(format!("progress \"{text}\" must be from 0 to 1 (or 0% to 100%)"))
    }
}

pub fn parse_button(text: &str) -> Result<Value, String> {
    let (id, label) = text.split_once('=').ok_or_else(|| format!("button \"{text}\" must look like id=Label, e.g. retry=Retry"))?;
    let (id, label) = (id.trim(), label.trim());
    if id.is_empty() || label.is_empty() {
        return Err(format!("button \"{text}\" needs both an id and a label"));
    }
    Ok(json!({ "id": id, "label": label }))
}

pub fn path(id: &str) -> String {
    format!("/v1/activities/{id}")
}

pub fn put(client: &Client, id: &str, body: &Map<String, Value>) -> Result<Value, String> {
    check_id(id)?;
    client.call("PUT", &path(id), Some(&Value::Object(body.clone())), Needs::Activities)
}

pub fn remove(client: &Client, id: &str) -> Result<Value, String> {
    check_id(id)?;
    client.call("DELETE", &path(id), None, Needs::Activities)
}

pub fn wait_once(client: &Client, id: &str, seconds: u64) -> Result<Outcome, String> {
    check_id(id)?;
    let seconds = seconds.clamp(1, MAX_WAIT_SECS);
    let url = format!("{}/wait?timeout={seconds}", path(id));
    let data = client.call_with("GET", &url, None, Needs::Activities, Duration::from_secs(seconds) + HTTP_SLACK)?;
    outcome(&data)
}

pub fn outcome(data: &Value) -> Result<Outcome, String> {
    let field = |name: &str| data.get(name).and_then(Value::as_str).unwrap_or_default().to_string();
    match data.get("event").and_then(Value::as_str) {
        Some("pressed") => Ok(Outcome::Pressed(field("button"))),
        Some("ended") => Ok(Outcome::Ended(field("state"))),
        Some("timeout") => Ok(Outcome::TimedOut(field("state"))),
        _ => Err(format!("Fuyu answered the wait with something unexpected: {data}")),
    }
}

pub fn wait(client: &Client, id: &str, limit: Option<Duration>) -> Result<Outcome, String> {
    let started = Instant::now();
    loop {
        let left = match limit {
            Some(limit) => match limit.checked_sub(started.elapsed()) {
                Some(left) if !left.is_zero() => left.as_secs() + u64::from(left.subsec_nanos() > 0),
                _ => return Ok(Outcome::TimedOut(String::new())),
            },
            None => MAX_WAIT_SECS,
        };
        match wait_once(client, id, left.min(MAX_WAIT_SECS))? {
            Outcome::TimedOut(_) if limit.is_none_or(|limit| started.elapsed() < limit) => continue,
            other => return Ok(other),
        }
    }
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
