use std::collections::BTreeMap;

use crate::json::Json;
use crate::transform::{encode_component, js_trim};

pub const MAX_TRUNCATE: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ref {
    Input,
    Prev,
    Now,
    Today,
    Param(String),
    Step(String),
    Secret(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    Url,
    Json,
    Trim,
    Lower,
    Upper,
    FirstLine,
    Truncate(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Value(Ref, Vec<Filter>),
}

#[derive(Debug, Clone, Default)]
pub struct Values {
    pub input: Json,
    pub prev: Option<Json>,
    pub now: String,
    pub today: String,
    pub params: BTreeMap<String, Json>,
    pub steps: BTreeMap<String, Json>,
    pub secrets: BTreeMap<String, String>,
}

impl Values {
    fn raw(&self, found: &Ref) -> Json {
        match found {
            Ref::Input => self.input.clone(),
            Ref::Prev => self.prev.clone().unwrap_or_default(),
            Ref::Now => Json::Str(self.now.clone()),
            Ref::Today => Json::Str(self.today.clone()),
            Ref::Param(name) => self.params.get(name).cloned().unwrap_or_default(),
            Ref::Step(name) => self.steps.get(name).cloned().unwrap_or_default(),
            Ref::Secret(name) => self.secrets.get(name).cloned().map(Json::Str).unwrap_or_default(),
        }
    }
}

pub fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    text.len() <= 32
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn filter(text: &str) -> Result<Filter, String> {
    let (name, arg) = match text.split_once(':') {
        Some((name, arg)) => (name, Some(arg)),
        None => (text, None),
    };
    let plain = match name {
        "url" => Filter::Url,
        "json" => Filter::Json,
        "trim" => Filter::Trim,
        "lower" => Filter::Lower,
        "upper" => Filter::Upper,
        "first-line" => Filter::FirstLine,
        "truncate" => {
            let count = arg
                .filter(|arg| !arg.starts_with('0') && !arg.is_empty() && arg.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|arg| arg.parse::<usize>().ok())
                .filter(|count| (1..=MAX_TRUNCATE).contains(count));
            return count.map(Filter::Truncate).ok_or_else(|| format!("truncate needs a whole number from 1 to {MAX_TRUNCATE}, as truncate:<n>"));
        }
        _ => return Err(format!("unknown filter \"{name}\"")),
    };
    match arg {
        None => Ok(plain),
        Some(_) => Err(format!("filter \"{name}\" takes no argument")),
    }
}

fn expression(source: &str) -> Result<Part, String> {
    let mut pieces = source.split('|').map(str::trim);
    let head = pieces.next().unwrap_or_default();
    let (root, key) = match head.split_once('.') {
        Some((root, key)) => (root, Some(key)),
        None => (head, None),
    };
    let unknown = || format!("unknown variable \"{head}\"");
    let found = match (root, key) {
        ("input", None) => Ref::Input,
        ("prev", None) => Ref::Prev,
        ("now", None) => Ref::Now,
        ("today", None) => Ref::Today,
        ("params", Some(name)) if is_name(name) => Ref::Param(name.into()),
        ("steps", Some(name)) if is_name(name) => Ref::Step(name.into()),
        ("secret", Some(name)) if is_name(name) => Ref::Secret(name.into()),
        _ => return Err(unknown()),
    };
    let filters = pieces.map(filter).collect::<Result<Vec<_>, _>>()?;
    Ok(Part::Value(found, filters))
}

pub fn parse(text: &str) -> (Vec<Part>, Vec<String>) {
    let (mut parts, mut errors, mut at) = (Vec::new(), Vec::new(), 0);
    while at < text.len() {
        let Some(open) = text[at..].find("{{").map(|found| found + at) else {
            parts.push(Part::Text(text[at..].into()));
            break;
        };
        if open > at {
            parts.push(Part::Text(text[at..open].into()));
        }
        let Some(close) = text[open + 2..].find("}}").map(|found| found + open + 2) else {
            errors.push(format!("\"{{{{\" at {open} is never closed with \"}}}}\""));
            break;
        };
        match expression(text[open + 2..close].trim()) {
            Ok(part) => parts.push(part),
            Err(error) => errors.push(error),
        }
        at = close + 2;
    }
    (parts, errors)
}

pub fn refs(text: &str) -> Vec<Ref> {
    let found = |part| match part {
        Part::Value(found, _) => Some(found),
        Part::Text(_) => None,
    };
    parse(text).0.into_iter().filter_map(found).collect()
}

fn apply(value: String, filter: &Filter) -> String {
    match filter {
        Filter::Url => encode_component(&value),
        Filter::Json => serde_json::to_string(&value).unwrap_or_default(),
        Filter::Trim => js_trim(&value).to_owned(),
        Filter::Lower => value.to_lowercase(),
        Filter::Upper => value.to_uppercase(),
        Filter::FirstLine => value.split(['\r', '\n']).next().unwrap_or_default().to_owned(),
        Filter::Truncate(count) => value.chars().take(*count).collect(),
    }
}

fn parts_of(text: &str) -> Result<Vec<Part>, String> {
    let (parts, errors) = parse(text);
    match errors.into_iter().next() {
        Some(error) => Err(error),
        None => Ok(parts),
    }
}

pub fn render(text: &str, values: &Values, limit: usize) -> Result<String, String> {
    let mut out = String::new();
    for part in parts_of(text)? {
        match part {
            Part::Text(text) => out.push_str(&text),
            Part::Value(found, filters) => out.push_str(&filters.iter().fold(values.raw(&found).text(), apply)),
        }
        if out.len() > limit {
            return Err("too-large".into());
        }
    }
    Ok(out)
}

pub fn render_value(value: &serde_json::Value, values: &Values, limit: usize) -> Result<Json, String> {
    use serde_json::Value;
    Ok(match value {
        Value::String(text) => {
            if let [Part::Value(found, filters)] = parts_of(text)?.as_slice()
                && filters.is_empty()
            {
                let raw = values.raw(found);
                if !matches!(raw, Json::Str(_) | Json::Null) {
                    return Ok(raw);
                }
            }
            Json::Str(render(text, values, limit)?)
        }
        Value::Array(items) => Json::Arr(items.iter().map(|item| render_value(item, values, limit)).collect::<Result<_, _>>()?),
        Value::Object(entries) => {
            Json::Obj(entries.iter().map(|(key, item)| Ok((key.clone(), render_value(item, values, limit)?))).collect::<Result<_, String>>()?)
        }
        Value::Null => Json::Null,
        Value::Bool(value) => Json::Bool(*value),
        Value::Number(value) => Json::Num(value.as_f64().unwrap_or_default()),
    })
}
