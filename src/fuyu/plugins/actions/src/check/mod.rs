mod steps;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

pub use steps::HIGH_RISK_SERVICES;
pub(crate) use steps::refs_in;

use crate::regex::Regex;
use crate::template::{self, Part, Ref, is_name};

pub const MOST_BYTES: usize = 64 * 1024;
pub const MOST_STEPS: usize = 20;
pub const MOST_PARAMS: usize = 4;
pub const INPUTS: &[&str] = &["none", "text", "url", "file", "files", "image", "json"];
pub const MATCHES: &[&str] = &["url", "email", "number", "path", "json", "timestamp"];
pub const SURFACES: &[&str] = &["clipboard", "selection", "search", "island", "hotkey"];
const TOP: &[&str] = &[
    "format", "id", "version", "title", "description", "icon", "keywords", "keyword", "engines", "platforms", "accepts", "params", "surfaces", "keybinding", "steps",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: String,
    pub message: String,
}

#[derive(Default)]
pub struct Report {
    pub errors: Vec<Problem>,
}

impl Report {
    pub fn error(&mut self, path: &str, message: impl Into<String>) {
        if self.errors.len() < 20 {
            self.errors.push(Problem { path: path.into(), message: message.into() });
        }
    }

    pub fn check(&mut self, ok: bool, path: &str, message: impl Into<String>) -> bool {
        if !ok {
            self.error(path, message);
        }
        ok
    }
}

#[derive(Clone)]
pub(crate) struct Scope {
    pub input: bool,
    pub params: BTreeSet<String>,
    pub steps: BTreeMap<String, bool>,
    pub prev: bool,
}

pub(crate) fn text(value: Option<&Value>) -> bool {
    value.and_then(Value::as_str).is_some_and(|text| !crate::transform::js_trim(text).is_empty())
}

pub(crate) fn whole(value: &Value) -> Option<i64> {
    let number = value.as_f64()?;
    (number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0).then_some(number as i64)
}

pub fn market_id(id: &str) -> bool {
    let Some((scope, name)) = id.strip_prefix('@').and_then(|rest| rest.split_once('/')) else { return false };
    let plain = |part: &str, extra: &str| {
        let mut chars = part.chars();
        chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || extra.contains(c))
    };
    id.len() <= 214 && plain(scope, "-") && plain(name, "._-")
}

pub fn local_id(id: &str) -> bool {
    id.strip_prefix("local/").is_some_and(|rest| rest.len() == 8 && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

fn local_text(value: Option<&Value>, market: bool) -> bool {
    let Some(value) = value else { return false };
    if market {
        return value.is_object() && text(value.get("zh-CN")) && text(value.get("en"));
    }
    match value {
        Value::Object(entries) => !entries.is_empty() && entries.iter().all(|(key, item)| (key == "zh-CN" || key == "en") && text(Some(item))),
        other => text(Some(other)),
    }
}

pub(crate) fn templated(report: &mut Report, scope: &Scope, value: Option<&Value>, path: &str, secret: bool) {
    let Some(value) = value.and_then(Value::as_str) else {
        report.error(path, "must be text");
        return;
    };
    let (parts, errors) = template::parse(value);
    errors.into_iter().for_each(|message| report.error(path, message));
    for part in parts {
        let Part::Value(found, _) = part else { continue };
        match found {
            Ref::Input => {
                report.check(scope.input, path, "uses {{input}}, but accepts.input is \"none\"");
            }
            Ref::Param(name) => {
                report.check(scope.params.contains(&name), path, format!("params.{name} is not one of the action's params"));
            }
            Ref::Prev => {
                report.check(scope.prev, path, "{{prev}} needs an earlier step with an output");
            }
            Ref::Secret(_) => {
                report.check(secret, path, "{{secret.*}} is only allowed in an http step's header values and body");
            }
            Ref::Step(name) => match scope.steps.get(&name) {
                None => report.error(path, format!("steps.{name} must name an earlier step's id")),
                Some(output) => {
                    report.check(*output, path, format!("step \"{name}\" has no output"));
                }
            },
            Ref::Now | Ref::Today => {}
        }
    }
}

pub(crate) fn regex(report: &mut Report, value: Option<&Value>, path: &str) -> Option<usize> {
    let Some(pattern) = value.and_then(Value::as_str).filter(|pattern| !pattern.is_empty()) else {
        report.error(path, "must be a regular expression");
        return None;
    };
    if !report.check(pattern.encode_utf16().count() <= 200, path, "must be at most 200 characters") {
        return None;
    }
    match Regex::new(pattern, false) {
        Ok(found) => Some(found.groups()),
        Err(_) => {
            report.error(path, "is not a valid regular expression");
            None
        }
    }
}

fn accepts(report: &mut Report, value: &Value, format: i64) {
    if !report.check(value.is_object(), "accepts", "must be an object like { \"input\": \"text\" }") {
        return;
    }
    let allowed = if format == 2 { INPUTS } else { &INPUTS[..2] };
    let input = value.get("input").and_then(Value::as_str);
    let Some(input) = input.filter(|input| allowed.contains(input)) else {
        report.error("accepts.input", format!("must be one of {}", allowed.join(", ")));
        return;
    };
    let textual = input == "text" || input == "url";
    for key in ["match", "minLength", "maxLength"] {
        if value.get(key).is_some() {
            report.check(textual, &format!("accepts.{key}"), "only applies when input is \"text\" or \"url\"");
        }
    }
    if !textual {
        return;
    }
    match value.get("match") {
        None => {}
        Some(found @ Value::Object(_)) => {
            regex(report, found.get("regex"), "accepts.match.regex");
        }
        Some(found) => {
            let known = found.as_str().is_some_and(|kind| MATCHES.contains(&kind));
            report.check(known, "accepts.match", format!("must be one of {} or {{ \"regex\": \"…\" }}", MATCHES.join(", ")));
        }
    }
    let least = value.get("minLength").map(|value| whole(value).filter(|least| *least >= 0));
    let most = value.get("maxLength").map(|value| whole(value).filter(|most| *most >= 1));
    report.check(least != Some(None), "accepts.minLength", "must be a whole number, 0 or more");
    report.check(most != Some(None), "accepts.maxLength", "must be a whole number, 1 or more");
    if let (Some(Some(least)), Some(Some(most))) = (least, most) {
        report.check(least <= most, "accepts.maxLength", "must not be less than minLength");
    }
}

fn param(report: &mut Report, value: &Value, path: &str, ids: &mut BTreeSet<String>, market: bool) {
    if !report.check(value.is_object(), path, "must be an object") {
        return;
    }
    let id = value.get("id").and_then(Value::as_str).filter(|id| is_name(id));
    match id {
        Some(id) => {
            report.check(ids.insert(id.into()), &format!("{path}.id"), "is used by another param");
        }
        None => report.error(&format!("{path}.id"), "must be a letter then letters, digits, _ or -, at most 32"),
    }
    report.check(local_text(value.get("label"), market), &format!("{path}.label"), "must be text, or zh-CN and en");
    let kind = value.get("type").and_then(Value::as_str).unwrap_or_default();
    if !report.check(["text", "number", "select", "boolean"].contains(&kind), &format!("{path}.type"), "must be one of text, number, select, boolean") {
        return;
    }
    let options = value.get("options");
    if kind == "select" {
        let listed: Vec<&str> = options.and_then(Value::as_array).map(|items| items.iter().filter_map(|item| item.as_str().filter(|item| text(Some(&Value::from(*item))))).collect()).unwrap_or_default();
        let all = options.and_then(Value::as_array).map_or(0, Vec::len);
        let distinct: BTreeSet<&str> = listed.iter().copied().collect();
        report.check((1..=32).contains(&all) && listed.len() == all && distinct.len() == all, &format!("{path}.options"), "must list 1 to 32 different options");
    } else {
        report.check(options.is_none(), &format!("{path}.options"), "only a \"select\" param has options");
    }
    if let Some(default) = value.get("default") {
        let ok = match kind {
            "text" => default.is_string(),
            "number" => default.is_number(),
            "boolean" => default.is_boolean(),
            _ => options.and_then(Value::as_array).is_some_and(|items| items.contains(default)),
        };
        report.check(ok, &format!("{path}.default"), "does not fit the param's type");
    }
    if let Some(remember) = value.get("remember") {
        report.check(remember.is_boolean(), &format!("{path}.remember"), "must be true or false");
    }
}

fn distinct(value: &Value, known: &[&str]) -> bool {
    let Some(items) = value.as_array() else { return false };
    let found: BTreeSet<&str> = items.iter().filter_map(Value::as_str).filter(|item| known.contains(item)).collect();
    !items.is_empty() && found.len() == items.len()
}

fn icon(value: &str) -> bool {
    if let Some(emoji) = value.strip_prefix("emoji:") {
        return (1..=8).contains(&emoji.chars().count());
    }
    if let Some(letters) = value.strip_prefix("text:") {
        return (1..=3).contains(&letters.chars().count());
    }
    !value.is_empty() && value.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

fn version(value: &str) -> bool {
    let core = value.split(['-', '+']).next().unwrap_or_default();
    let numbers: Vec<&str> = core.split('.').collect();
    numbers.len() == 3 && numbers.iter().all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn header(report: &mut Report, doc: &Map<String, Value>, market: bool) {
    let format = doc.get("format").and_then(whole);
    report.check(matches!(format, Some(1 | 2)), "format", "must be 1 or 2");
    if market || doc.get("version").is_some() {
        report.check(doc.get("version").and_then(Value::as_str).is_some_and(version), "version", "must be a semver version");
    }
    report.check(local_text(doc.get("title"), market), "title", if market { "needs zh-CN and en" } else { "must be text, or zh-CN and en" });
    if market || doc.get("description").is_some() {
        report.check(local_text(doc.get("description"), market), "description", "must be text, or zh-CN and en");
    }
    if let Some(found) = doc.get("icon") {
        report.check(found.as_str().is_some_and(icon), "icon", "must be a lucide icon name, emoji:<emoji> or text:<1-3 characters>");
    }
    if let Some(found) = doc.get("keywords") {
        let ok = found.as_array().is_some_and(|words| words.len() <= 16 && words.iter().all(|word| text(Some(word)) && word.as_str().is_some_and(|word| word.encode_utf16().count() <= 32)));
        report.check(ok, "keywords", "must be a list of at most 16 words, each at most 32 characters");
    }
    if let Some(found) = doc.get("keyword") {
        let ok = found.as_str().is_some_and(|word| (1..=16).contains(&word.chars().count()) && !word.chars().any(|c| c.is_whitespace() || matches!(c, '{' | '|' | '}')));
        report.check(ok, "keyword", "must be 1 to 16 characters without spaces, {, } or |");
    }
    if market || doc.get("engines").is_some() {
        report.check(doc.get("engines").is_some_and(|engines| text(engines.get("fuyu"))), "engines.fuyu", "must be a version range");
    }
    if let Some(found) = doc.get("platforms") {
        report.check(distinct(found, &["windows", "macos"]), "platforms", "must list some of windows, macos");
    }
    if let Some(found) = doc.get("keybinding") {
        report.check(text(Some(found)) && found.as_str().is_some_and(|key| key.len() <= 64), "keybinding", "must be a shortcut like Ctrl+Alt+K");
    }
}

pub fn input_of(doc: &Value) -> &str {
    let input = doc.pointer("/accepts/input").and_then(Value::as_str).unwrap_or("none");
    INPUTS.iter().find(|known| **known == input).copied().unwrap_or("none")
}

pub fn surfaces_of(doc: &Value) -> Vec<String> {
    match doc.get("surfaces").and_then(Value::as_array) {
        Some(items) => items.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        None if input_of(doc) != "none" => ["selection", "clipboard", "search"].map(str::to_owned).to_vec(),
        None => ["search", "island"].map(str::to_owned).to_vec(),
    }
}

pub fn check(doc: &Value) -> Vec<Problem> {
    let mut report = Report::default();
    let Some(entries) = doc.as_object() else {
        report.error("", "must be a JSON object");
        return report.errors;
    };
    for key in entries.keys() {
        report.check(TOP.contains(&key.as_str()), key, "is not a field this version knows");
    }
    let id = doc.get("id").and_then(Value::as_str).unwrap_or_default();
    let market = market_id(id);
    report.check(market || local_id(id), "id", "must be @<github user>/<name> or local/<8 lowercase letters or digits>");
    header(&mut report, entries, market);
    let format = doc.get("format").and_then(whole).unwrap_or(1);
    if let Some(found) = doc.get("accepts") {
        accepts(&mut report, found, format);
    }
    let input = input_of(doc);
    let mut params = BTreeSet::new();
    if let Some(found) = doc.get("params") {
        let items = found.as_array().filter(|items| items.len() <= MOST_PARAMS);
        match items {
            Some(items) => items.iter().enumerate().for_each(|(at, item)| param(&mut report, item, &format!("params[{at}]"), &mut params, market)),
            None => report.error("params", "must be a list of at most 4"),
        }
    }
    if let Some(found) = doc.get("surfaces") {
        if report.check(distinct(found, SURFACES), "surfaces", "must list some of clipboard, selection, search, island, hotkey, each once") && input == "none" {
            let gives = found.as_array().is_some_and(|items| items.iter().any(|item| item == "clipboard" || item == "selection"));
            report.check(!gives, "surfaces", "clipboard and selection give the action text, but accepts.input is \"none\"");
        }
    }
    let scope = Scope { input: input != "none", params, steps: BTreeMap::new(), prev: false };
    let mut count = 0;
    steps::list(&mut report, &mut scope.clone(), doc.get("steps"), "steps", 0, &mut count);
    report.errors
}
