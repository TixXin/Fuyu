use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::summary::{Risk, Summary};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    #[default]
    Arrived,
    Here,
    Old,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trust {
    pub content: String,
    pub risk: Risk,
    pub domains: BTreeSet<String>,
    pub plugins: BTreeSet<String>,
    pub services: BTreeSet<String>,
    pub ai: bool,
    pub always: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    First,
    Changed,
    Command,
}

impl Why {
    pub fn key(self) -> &'static str {
        match self {
            Why::First => "why.first",
            Why::Changed => "why.changed",
            Why::Command => "why.command",
        }
    }
}

pub fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn content_print(doc: &Value) -> String {
    let part = |key| doc.get(key).cloned().unwrap_or_default();
    digest(&json!({ "accepts": part("accepts"), "params": part("params"), "steps": part("steps") }).to_string())
}

pub fn why_ask(origin: Origin, summary: &Summary, print: &str, trust: Option<&Trust>) -> Option<Why> {
    if summary.risk < Risk::Medium && origin == Origin::Here {
        return None;
    }
    let Some(trust) = trust else { return Some(Why::First) };
    let known = summary.domains.is_subset(&trust.domains)
        && summary.plugins.is_subset(&trust.plugins)
        && summary.services.is_subset(&trust.services)
        && (!summary.ai || trust.ai);
    if !known || trust.content != print {
        return Some(Why::Changed);
    }
    (summary.risk == Risk::High && !trust.always).then_some(Why::Command)
}

pub fn trust_of(summary: &Summary, always: bool, before: Option<&Trust>, print: &str) -> Trust {
    let kept = before.is_some_and(|before| before.always && summary.risk == Risk::High && before.content == print);
    Trust {
        content: print.into(),
        risk: summary.risk,
        domains: summary.domains.clone(),
        plugins: summary.plugins.clone(),
        services: summary.services.clone(),
        ai: summary.ai,
        always: always || kept,
    }
}

fn param_value(param: &Value, value: &Value) -> Option<Value> {
    match param.get("type").and_then(Value::as_str)? {
        "boolean" => match value {
            Value::Bool(_) => Some(value.clone()),
            Value::String(text) if text == "true" || text == "false" => Some(Value::Bool(text == "true")),
            _ => None,
        },
        "number" => {
            let number = match value {
                Value::Number(number) => number.as_f64(),
                Value::String(text) => text.trim().parse::<f64>().ok(),
                _ => None,
            };
            let number = number.filter(|number| number.is_finite())?;
            Some(if number.fract() == 0.0 && number.abs() < 9e15 { Value::from(number as i64) } else { Value::from(number) })
        }
        kind => {
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                _ => return None,
            };
            let listed = || param.get("options").and_then(Value::as_array).is_some_and(|options| options.iter().any(|option| option.as_str() == Some(&text)));
            (kind != "select" || listed()).then_some(Value::String(text))
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params {
    pub values: BTreeMap<String, Value>,
    pub ask: Vec<String>,
    pub keep: BTreeMap<String, Value>,
}

pub fn resolve_params(doc: &Value, given: Option<&BTreeMap<String, Value>>, remembered: &BTreeMap<String, Value>) -> Params {
    let mut out = Params::default();
    for param in doc.get("params").and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = param.get("id").and_then(Value::as_str) else { continue };
        let remember = param.get("remember").and_then(Value::as_bool) == Some(true);
        let from_caller = given.and_then(|given| given.get(id)).and_then(|value| param_value(param, value));
        let from_memory = remember.then(|| remembered.get(id)).flatten().and_then(|value| param_value(param, value));
        let boolean = param.get("type").and_then(Value::as_str) == Some("boolean");
        let value = from_caller
            .clone()
            .or_else(|| from_memory.clone())
            .or_else(|| param.get("default").cloned())
            .unwrap_or_else(|| if boolean { Value::Bool(false) } else { Value::String(String::new()) });
        out.values.insert(id.into(), value);
        if remember && let Some(value) = from_caller {
            out.keep.insert(id.into(), value);
        }
        if given.is_none() && from_memory.is_none() {
            out.ask.push(id.into());
        }
    }
    out
}
