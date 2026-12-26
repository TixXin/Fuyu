use fuyu_plugin::api::Failure;
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Map, Value};

use crate::wire::cut;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refused {
    pub code: String,
    pub message: String,
}

impl Refused {
    pub fn new(code: &str, message: impl Into<String>) -> Refused {
        Refused { code: cut(code, 64), message: cut(&message.into(), 512) }
    }

    pub fn params(message: impl Into<String>) -> Refused {
        Refused::new("BAD_PARAMS", message)
    }
}

impl From<Failure> for Refused {
    fn from(failure: Failure) -> Self {
        Refused::new("UNAVAILABLE", failure.message)
    }
}

pub type Reply = Result<Box<RawValue>, Refused>;

pub fn whole(value: &impl Serialize) -> Reply {
    to_raw_value(value).map_err(|error| Refused::new("FAILED", error.to_string()))
}

#[derive(Debug, Deserialize)]
pub struct Request {
    pub t: String,
    pub id: i64,
    pub m: String,
    #[serde(default)]
    pub p: Value,
}

impl Request {
    pub fn read(bytes: &[u8]) -> Option<Request> {
        let request: Request = serde_json::from_slice(bytes).ok()?;
        let safe = request.id.unsigned_abs() < 1 << 53;
        (request.t == "req" && safe && is_method(&request.m)).then_some(request)
    }
}

fn is_method(name: &str) -> bool {
    name.split('.').all(|part| part.starts_with(|first: char| first.is_ascii_lowercase()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

#[derive(Serialize)]
struct Answer<'a, T> {
    t: &'a str,
    id: i64,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    r: Option<&'a T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    e: Option<&'a Refused>,
}

pub fn answer<T: Serialize>(id: i64, reply: &Result<T, Refused>) -> Vec<u8> {
    let answer = Answer { t: "res", id, ok: reply.is_ok(), r: reply.as_ref().ok(), e: reply.as_ref().err() };
    serde_json::to_vec(&answer).unwrap_or_default()
}

#[derive(Serialize)]
struct Event<'a, T> {
    t: &'a str,
    n: &'a str,
    d: &'a T,
}

pub fn event<T: Serialize>(name: &str, data: &T) -> Vec<u8> {
    serde_json::to_vec(&Event { t: "evt", n: name, d: data }).unwrap_or_default()
}

pub struct Params<'a>(pub Option<&'a Map<String, Value>>);

impl<'a> Params<'a> {
    pub fn of(value: &'a Value) -> Params<'a> {
        Params(value.as_object())
    }

    pub fn raw(&self, key: &str) -> Option<&'a Value> {
        self.0?.get(key)
    }

    pub fn text(&self, key: &str, most: usize) -> Result<&'a str, Refused> {
        self.maybe_text(key, most)?.ok_or_else(|| bad_text(key, most))
    }

    pub fn maybe_text(&self, key: &str, most: usize) -> Result<Option<&'a str>, Refused> {
        let Some(value) = self.raw(key) else { return Ok(None) };
        let text = value.as_str().filter(|text| !text.is_empty() && text.encode_utf16().count() <= most);
        text.map(Some).ok_or_else(|| bad_text(key, most))
    }

    pub fn maybe_integer(&self, key: &str, min: u64, max: u64) -> Result<Option<u64>, Refused> {
        let Some(value) = self.raw(key) else { return Ok(None) };
        let number = value.as_u64().filter(|number| (min..=max).contains(number));
        number.map(Some).ok_or_else(|| Refused::params(format!("{key} must be an integer from {min} to {max}")))
    }

    pub fn maybe_bool(&self, key: &str) -> Result<Option<bool>, Refused> {
        let Some(value) = self.raw(key) else { return Ok(None) };
        value.as_bool().map(Some).ok_or_else(|| Refused::params(format!("{key} must be true or false")))
    }
}

fn bad_text(key: &str, most: usize) -> Refused {
    Refused::params(format!("{key} must be text of at most {most} characters"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_a_whole_request_is_taken() {
        let read = |value: Value| Request::read(&serde_json::to_vec(&value).unwrap());
        assert_eq!(read(json!({"t":"req","id":1,"m":"agents.sessions"})).unwrap().m, "agents.sessions");
        for bad in [
            json!({"t":"res","id":1,"m":"a"}),
            json!({"t":"req","id":1.5,"m":"a"}),
            json!({"t":"req","id":1_u64 << 60,"m":"a"}),
            json!({"t":"req","id":1,"m":"Agents.x"}),
            json!({"t":"req","id":1,"m":"agents..x"}),
            json!({"t":"req","id":1,"m":"__proto__"}),
            json!({"t":"req","m":"a"}),
        ] {
            assert!(read(bad.clone()).is_none(), "{bad}");
        }
    }

    #[test]
    fn answers_and_events_keep_their_shape() {
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
        assert_eq!(text(answer(3, &Ok(Value::Null))), r#"{"t":"res","id":3,"ok":true,"r":null}"#);
        let refused: Reply = Err(Refused::new("UNKNOWN_METHOD", "unknown method x"));
        assert_eq!(text(answer(3, &refused)), r#"{"t":"res","id":3,"ok":false,"e":{"code":"UNKNOWN_METHOD","message":"unknown method x"}}"#);
        assert_eq!(text(event("a.b", &json!({}))), r#"{"t":"evt","n":"a.b","d":{}}"#);
        assert_eq!(Refused::new("X", "a".repeat(600)).message.len(), 512);
    }
}
