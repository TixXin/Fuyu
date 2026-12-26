pub mod command;

use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::local_api::{LocalApi, Needs};

pub const LONGEST_WAIT: u64 = 300;
const TO_ANSWER: Duration = Duration::from_secs(15);
const STATES: [&str; 4] = ["running", "waiting", "success", "failed"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Pressed(String),
    Ended(String),
    TimedOut(String),
}

pub fn check_id(id: &str) -> Result<(), String> {
    let fits = (1..=64).contains(&id.len()) && id.chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '-' | '_' | '.'));
    if fits { Ok(()) } else { Err(format!("activity id \"{id}\" must be 1-64 letters, digits, '-', '_' or '.'")) }
}

pub fn check_state(state: &str) -> Result<(), String> {
    if STATES.contains(&state) { Ok(()) } else { Err(format!("state must be one of {}", STATES.join(", "))) }
}

pub fn read_progress(text: &str) -> Result<f64, String> {
    let (number, whole) = match text.trim().strip_suffix('%') {
        Some(percent) => (percent.trim(), 100.0),
        None => (text.trim(), 1.0),
    };
    let value = number.parse::<f64>().map_err(|_| format!("progress \"{text}\" is not a number like 0.6 or 60%"))? / whole;
    if (0.0..=1.0).contains(&value) { Ok(value) } else { Err(format!("progress \"{text}\" must be from 0 to 1 (or 0% to 100%)")) }
}

pub fn read_button(text: &str) -> Result<Value, String> {
    let (id, label) = text.split_once('=').ok_or_else(|| format!("button \"{text}\" must look like id=Label, e.g. retry=Retry"))?;
    let (id, label) = (id.trim(), label.trim());
    if id.is_empty() || label.is_empty() {
        return Err(format!("button \"{text}\" needs both an id and a label"));
    }
    Ok(json!({ "id": id, "label": label }))
}

fn path(id: &str) -> String {
    format!("/v1/activities/{id}")
}

pub fn put(api: &LocalApi, id: &str, fields: Map<String, Value>) -> Result<Value, String> {
    check_id(id)?;
    api.call("PUT", &path(id), Some(&Value::Object(fields)), Needs::Activities)
}

pub fn remove(api: &LocalApi, id: &str) -> Result<Value, String> {
    check_id(id)?;
    api.call("DELETE", &path(id), None, Needs::Activities)
}

pub fn wait_once(api: &LocalApi, id: &str, seconds: u64) -> Result<Outcome, String> {
    check_id(id)?;
    let seconds = seconds.clamp(1, LONGEST_WAIT);
    let path = format!("{}/wait?timeout={seconds}", path(id));
    outcome(&api.call_within(Duration::from_secs(seconds) + TO_ANSWER, "GET", &path, None, Needs::Activities)?)
}

fn outcome(data: &Value) -> Result<Outcome, String> {
    let word = |name: &str| data.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    match data.get("event").and_then(Value::as_str) {
        Some("pressed") => Ok(Outcome::Pressed(word("button"))),
        Some("ended") => Ok(Outcome::Ended(word("state"))),
        Some("timeout") => Ok(Outcome::TimedOut(word("state"))),
        _ => Err(format!("Fuyu answered the wait with something unexpected: {data}")),
    }
}

pub fn wait(api: &LocalApi, id: &str, limit: Option<Duration>) -> Result<Outcome, String> {
    let begun = Instant::now();
    loop {
        let left = match limit.map(|limit| limit.saturating_sub(begun.elapsed())) {
            Some(left) if left.is_zero() => return Ok(Outcome::TimedOut(String::new())),
            Some(left) => left.as_secs() + u64::from(left.subsec_nanos() > 0),
            None => LONGEST_WAIT,
        };
        match wait_once(api, id, left.min(LONGEST_WAIT))? {
            Outcome::TimedOut(_) if limit.is_none_or(|limit| begun.elapsed() < limit) => {}
            other => return Ok(other),
        }
    }
}

#[cfg(test)]
mod tests;
