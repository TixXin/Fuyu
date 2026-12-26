use fuyu_system_base::Content;
use serde_json::{Map, Value, json};

use crate::config::is_valid_token;

pub const API_VERSION: u32 = 1;
pub const MAX_BODY_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct ApiCall {
    pub method: &'static str,
    pub params: Value,
    pub writes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
}

impl ApiError {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RequestHeaders {
    pub host: Option<String>,
    pub host_count: usize,
    pub origin: Option<String>,
    pub authorization: Option<String>,
    pub auth_count: usize,
}

impl RequestHeaders {
    pub fn from_pairs(pairs: &[(String, String)]) -> Self {
        let mut headers = Self::default();
        for (name, value) in pairs {
            if name.eq_ignore_ascii_case("host") {
                headers.host_count += 1;
                if headers.host.is_none() {
                    headers.host = Some(value.clone());
                }
            } else if name.eq_ignore_ascii_case("origin") {
                headers.origin = Some(value.clone());
            } else if name.eq_ignore_ascii_case("authorization") {
                headers.auth_count += 1;
                if headers.authorization.is_none() {
                    headers.authorization = Some(value.clone());
                }
            }
        }
        headers
    }
}

pub fn host_matches(host: &str, port: u16) -> bool {
    let loopback = format!("127.0.0.1:{port}");
    let localhost = format!("localhost:{port}");
    host.eq_ignore_ascii_case(&loopback) || host.eq_ignore_ascii_case(&localhost)
}

pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter().zip(right).fold(0_u8, |diff, (a, b)| diff | (a ^ b)) == 0
}

fn bearer_matches(header: &str, token: &str) -> bool {
    if token.is_empty() || !is_valid_token(token) {
        return false;
    }
    let Some((scheme, supplied)) = header.split_once(' ') else {
        return false;
    };
    scheme.eq_ignore_ascii_case("bearer") && constant_time_eq(supplied.as_bytes(), token.as_bytes())
}

pub fn check_access(headers: &RequestHeaders, token: &str, port: u16) -> Result<(), ApiError> {
    if headers.origin.is_some() {
        return Err(ApiError::new(403, "Requests from web pages are not allowed."));
    }
    let host_count = if headers.host_count == 0 && headers.host.is_some() {
        1
    } else {
        headers.host_count
    };
    let host_ok = host_count == 1 && headers.host.as_deref().is_some_and(|host| host_matches(host, port));
    if !host_ok {
        return Err(ApiError::new(403, "Unexpected Host header."));
    }
    let auth_count = if headers.auth_count == 0 && headers.authorization.is_some() {
        1
    } else {
        headers.auth_count
    };
    let token_ok = auth_count == 1
        && headers
            .authorization
            .as_deref()
            .is_some_and(|auth| bearer_matches(auth, token));
    if !token_ok {
        return Err(ApiError::new(401, "Missing or wrong access token."));
    }
    Ok(())
}

pub fn check_mounted_request(headers: &RequestHeaders, token: &str, port: u16) -> Result<(), ApiError> {
    if token.is_empty() || !is_valid_token(token) {
        return Err(ApiError::new(401, "Missing or wrong access token."));
    }
    if headers.origin.is_some() {
        return Err(ApiError::new(403, "Requests from web pages are not allowed."));
    }
    if headers.host_count > 1 {
        return Err(ApiError::new(403, "Unexpected Host header."));
    }
    if let Some(host) = headers.host.as_deref()
        && !host_matches(host, port)
    {
        return Err(ApiError::new(403, "Unexpected Host header."));
    }
    if headers.auth_count > 0 || headers.authorization.is_some() {
        let count = if headers.auth_count == 0 { 1 } else { headers.auth_count };
        let ok = count == 1
            && headers
                .authorization
                .as_deref()
                .is_some_and(|auth| bearer_matches(auth, token));
        if !ok {
            return Err(ApiError::new(401, "Missing or wrong access token."));
        }
    }
    Ok(())
}

pub fn extract_body(body: Option<&Content>) -> Result<&[u8], ApiError> {
    match body {
        None => Ok(&[]),
        Some(Content::Text(text)) if text.len() <= MAX_BODY_BYTES => Ok(text.as_bytes()),
        Some(Content::Bytes(bytes)) if bytes.0.len() <= MAX_BODY_BYTES => Ok(&bytes.0),
        Some(_) => Err(ApiError::new(413, "The body is too large.")),
    }
}

pub fn route(method: &str, url: &str, body: &[u8]) -> Result<ApiCall, ApiError> {
    let before_hash = url.split('#').next().unwrap_or("");
    let (path, query) = match before_hash.split_once('?') {
        Some((path, query)) => (path, query),
        None => (before_hash, ""),
    };
    route_parts(method, path, query, body)
}

pub fn route_parts(method: &str, path: &str, query: &str, body: &[u8]) -> Result<ApiCall, ApiError> {
    if body.len() > MAX_BODY_BYTES {
        return Err(ApiError::new(413, "The body is too large."));
    }
    let segments: Vec<&str> = path.trim_end_matches('/').split('/').skip(1).collect();
    let call = |name: &'static str, params: Value, writes: bool| ApiCall {
        method: name,
        params,
        writes,
    };
    match (method, segments.as_slice()) {
        ("GET", ["v1", "health"]) => Ok(call("health", Value::Null, false)),
        ("GET", ["v1", "todos"]) => Ok(call(
            "todos.list",
            query_object(query, &["date", "source", "externalId"]),
            false,
        )),
        ("GET", ["v1", "todos", "days"]) => Ok(call("todos.days", query_object(query, &["from", "to"]), false)),
        ("GET", ["v1", "todos", id]) => {
            let mut params = Map::new();
            params.insert("id".into(), Value::String(todo_id(id)?));
            Ok(call("todos.get", Value::Object(params), false))
        }
        ("POST", ["v1", "todos"]) => Ok(call("todos.add", body_object(body)?, true)),
        ("PATCH", ["v1", "todos", id]) => {
            let mut params = body_map(body)?;
            params.insert("id".into(), Value::String(todo_id(id)?));
            Ok(call("todos.update", Value::Object(params), true))
        }
        ("DELETE", ["v1", "todos", id]) => {
            let mut params = Map::new();
            params.insert("id".into(), Value::String(todo_id(id)?));
            Ok(call("todos.remove", Value::Object(params), true))
        }
        ("GET", ["v1", "note"]) => Ok(call("note.get", query_object(query, &["date"]), false)),
        ("PUT", ["v1", "note"]) => Ok(call("note.set", body_object(body)?, true)),
        ("GET", ["v1", "clipboard"]) => Ok(call(
            "clipboard.list",
            json!({ "limit": query_number(query, "limit") }),
            false,
        )),
        ("POST", ["v1", "clipboard", id]) => {
            let mut params = body_map(body)?;
            params.insert("id".into(), Value::String((*id).to_owned()));
            Ok(call("clipboard.change", Value::Object(params), false))
        }
        ("PUT", ["v1", "agent-status", source]) => {
            let mut params = body_map(body)?;
            params.insert("source".into(), Value::String((*source).to_owned()));
            Ok(call("agentStatus.report", Value::Object(params), true))
        }
        ("DELETE", ["v1", "agent-status", source]) => {
            let mut params = Map::new();
            params.insert("source".into(), Value::String((*source).to_owned()));
            Ok(call("agentStatus.clear", Value::Object(params), true))
        }
        ("POST", ["v1", "notify"]) => Ok(call("notify", body_object(body)?, false)),
        ("GET", ["v1", "activities"]) => Ok(call("activities.list", Value::Null, false)),
        ("PUT", ["v1", "activities", id]) => Ok(call(
            "activities.put",
            json!({ "id": id, "activity": body_object(body)? }),
            false,
        )),
        ("DELETE", ["v1", "activities", id]) => Ok(call("activities.remove", json!({ "id": id }), false)),
        ("GET", ["v1", "activities", id, "wait"]) => Ok(call(
            "activities.wait",
            json!({ "id": id, "timeout": query_number(query, "timeout") }),
            false,
        )),
        ("POST", ["v1", "ask"]) => Ok(call("ask", body_object(body)?, false)),
        ("GET", ["v1", "mcp", "tools"]) => Ok(call("pluginTools.list", Value::Null, false)),
        ("POST", ["v1", "mcp", "tools", "call"]) => Ok(call("pluginTools.call", body_object(body)?, false)),
        ("POST", ["v1", "mcp", "tools", "cancel"]) => Ok(call("pluginTools.cancel", body_object(body)?, false)),
        (
            _,
            ["v1", "health"]
            | ["v1", "todos"]
            | ["v1", "todos", _]
            | ["v1", "note"]
            | ["v1", "clipboard"]
            | ["v1", "clipboard", _]
            | ["v1", "agent-status", _]
            | ["v1", "notify"]
            | ["v1", "ask"],
        )
        | (_, ["v1", "mcp", "tools"] | ["v1", "mcp", "tools", "call" | "cancel"])
        | (_, ["v1", "activities"] | ["v1", "activities", _] | ["v1", "activities", _, "wait"]) => {
            Err(ApiError::new(405, "Method not allowed for this path."))
        }
        _ => Err(ApiError::new(404, "Unknown path.")),
    }
}

fn query_number(query: &str, name: &str) -> u64 {
    query_param(query, name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

pub fn query_param(query: &str, name: &str) -> Option<String> {
    let clean = query.split('#').next().unwrap_or(query);
    clean
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| percent_decode(&value.replace('+', " ")))
}

fn query_object(query: &str, names: &[&str]) -> Value {
    let mut params = Map::new();
    for name in names {
        if let Some(value) = query_param(query, name) {
            params.insert((*name).to_owned(), Value::String(value));
        }
    }
    if params.is_empty() {
        Value::Null
    } else {
        Value::Object(params)
    }
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex_nibble(bytes[index + 1]), hex_nibble(bytes[index + 2]))
        {
            out.push((high << 4) | low);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

pub fn body_object(body: &[u8]) -> Result<Value, ApiError> {
    body_map(body).map(Value::Object)
}

pub fn body_map(body: &[u8]) -> Result<Map<String, Value>, ApiError> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Map::new());
    }
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(ApiError::new(400, "The body must be a JSON object.")),
        Err(error) => Err(ApiError::new(400, format!("Invalid JSON: {error}"))),
    }
}

pub fn todo_id(segment: &str) -> Result<String, ApiError> {
    let valid = !segment.is_empty()
        && segment.len() <= 64
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b'.');
    if valid {
        Ok(segment.to_owned())
    } else {
        Err(ApiError::new(404, "Todo not found."))
    }
}
