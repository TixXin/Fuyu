use serde_json::Value;

use super::{MOST_STEPS, Report, Scope, regex, templated, text, whole};
use crate::template::{self, is_name};
use crate::url;

pub const HIGH_RISK_SERVICES: &[&str] = &[
    "secrets/v1", "accounts/v1", "input/v1", "computer-control/v1", "system-control/v1", "approvals/v1", "capture/v1", "drag/v1", "mcp.client/v1",
];
const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];
const AI_TASKS: &[&str] = &["summarize", "polish", "grammar", "translate"];
const SHOW_ACTIONS: &[&str] = &["copy", "paste", "todo"];
const FORBIDDEN_HEADERS: &[&str] = &["host", "content-length", "transfer-encoding", "connection", "cookie"];
const BRANCH_CONDITIONS: &[&str] = &["contains", "equals", "matches", "kind", "exists", "notEmpty"];
const DEPTH: usize = 3;
const JSON_DEPTH: usize = 8;

fn field<'a>(step: &'a Value, key: &str) -> Option<&'a Value> {
    step.get(key)
}

fn at(path: &str, key: &str) -> String {
    format!("{path}.{key}")
}

fn fixed(report: &mut Report, value: Option<&Value>, path: &str, what: &str) -> bool {
    if !report.check(text(value), path, format!("must be {what}")) {
        return false;
    }
    let written = value.and_then(Value::as_str).is_some_and(|value| !value.contains("{{"));
    report.check(written, path, "must be written out; {{…}} is not allowed here")
}

fn optional(report: &mut Report, scope: &Scope, step: &Value, key: &str, path: &str) {
    if let Some(value) = field(step, key) {
        templated(report, scope, Some(value), &at(path, key), false);
    }
}

fn flag(report: &mut Report, step: &Value, key: &str, path: &str) {
    if let Some(value) = field(step, key) {
        report.check(value.is_boolean(), &at(path, key), "must be true or false");
    }
}

fn integer(report: &mut Report, step: &Value, key: &str, path: &str, most: i64) {
    if let Some(value) = field(step, key) {
        report.check(whole(value).is_some_and(|n| (1..=most).contains(&n)), &at(path, key), format!("must be a whole number from 1 to {most}"));
    }
}

fn json_path(report: &mut Report, value: Option<&Value>, path: &str) {
    let ok = value.and_then(Value::as_str).is_some_and(|value| {
        value.len() <= 200 && value.split('.').all(|part| !part.is_empty() && !part.chars().any(|c| c.is_whitespace() || c == '[' || c == ']'))
    });
    report.check(ok, path, "must be a dot path like data.items.0.name");
}

fn json_template(report: &mut Report, scope: &Scope, value: &Value, path: &str, secret: bool, depth: usize) {
    if !report.check(depth <= JSON_DEPTH, path, "is nested deeper than 8 levels") {
        return;
    }
    match value {
        Value::String(_) => templated(report, scope, Some(value), path, secret),
        Value::Array(items) => items.iter().enumerate().for_each(|(i, item)| json_template(report, scope, item, &format!("{path}[{i}]"), secret, depth + 1)),
        Value::Object(entries) => {
            for (key, item) in entries {
                report.check(!key.contains("{{"), &at(path, key), "a key must be written out; {{…}} is only allowed in values");
                json_template(report, scope, item, &at(path, key), secret, depth + 1);
            }
        }
        _ => {}
    }
}

fn input_ref(report: &mut Report, scope: &Scope, value: &Value, path: &str) {
    let bad = "must be \"input\", \"prev\", or \"steps.<id>\"";
    match value.as_str() {
        Some("input") => {
            report.check(scope.input, path, "references \"input\", but accepts.input is \"none\"");
        }
        Some("prev") => {
            report.check(scope.prev, path, "\"prev\" needs an earlier step with an output");
        }
        Some(other) => match other.strip_prefix("steps.").filter(|id| is_name(id)) {
            Some(id) => match scope.steps.get(id) {
                None => report.error(path, format!("steps.{id} must name an earlier step's id")),
                Some(output) => {
                    report.check(*output, path, format!("step \"{id}\" has no output"));
                }
            },
            None => report.error(path, bad),
        },
        None => report.error(path, bad),
    }
}

fn address(report: &mut Report, scope: &Scope, step: &Value, path: &str, schemes: &[&str]) {
    let value = field(step, "url");
    templated(report, scope, value, &at(path, "url"), false);
    if let Some(value) = value.and_then(Value::as_str)
        && let Err(why) = url::target(value, schemes)
    {
        report.error(&at(path, "url"), why);
    }
}

fn header_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&b))
}

fn http(report: &mut Report, scope: &Scope, step: &Value, path: &str) {
    let method = field(step, "method").and_then(Value::as_str).unwrap_or_default();
    report.check(METHODS.contains(&method), &at(path, "method"), format!("must be one of {}", METHODS.join(", ")));
    address(report, scope, step, path, url::WEB);
    if let Some(headers) = field(step, "headers") {
        match headers.as_object().filter(|headers| headers.len() <= 32) {
            None => report.error(&at(path, "headers"), "must map at most 32 header names to text"),
            Some(headers) => {
                for (name, value) in headers {
                    let here = format!("{path}.headers.{name}");
                    if !report.check(header_name(name), &here, "is not a valid header name") {
                        continue;
                    }
                    if !report.check(!FORBIDDEN_HEADERS.contains(&name.to_ascii_lowercase().as_str()), &here, "is set by Fuyu and cannot be written here") {
                        continue;
                    }
                    if let Some(value) = value.as_str() {
                        report.check(!value.contains(['\r', '\n']), &here, "must be one line");
                    }
                    templated(report, scope, Some(value), &here, true);
                }
            }
        }
    }
    let (body, json) = (field(step, "body"), field(step, "json"));
    report.check(body.is_none() || json.is_none(), &at(path, "json"), "write either body or json, not both");
    if body.is_some() || json.is_some() {
        report.check(method != "GET" && method != "HEAD", &at(path, "body"), format!("a {method} request has no body"));
    }
    if let Some(body) = body {
        templated(report, scope, Some(body), &at(path, "body"), true);
    }
    if let Some(json) = json {
        json_template(report, scope, json, &at(path, "json"), true, 0);
    }
    if field(step, "pick").is_some() {
        json_path(report, field(step, "pick"), &at(path, "pick"));
    }
    integer(report, step, "timeoutMs", path, 30_000);
}

fn transform(report: &mut Report, scope: &Scope, step: &Value, path: &str) -> Vec<&'static str> {
    templated(report, scope, field(step, "text"), &at(path, "text"), false);
    let op = field(step, "op").and_then(Value::as_str).unwrap_or_default();
    let mut fields = vec!["op", "text"];
    match op {
        "trim" | "upper" | "lower" | "url-encode" | "url-decode" | "base64-encode" | "base64-decode" | "json-format" | "template" => {}
        "replace" | "extract" => {
            fields.extend(["pattern", "ignoreCase"]);
            flag(report, step, "ignoreCase", path);
            let groups = regex(report, field(step, "pattern"), &at(path, "pattern"));
            if op == "replace" {
                fields.push("replacement");
                templated(report, scope, field(step, "replacement"), &at(path, "replacement"), false);
            } else {
                fields.push("group");
                if let (Some(groups), Some(group)) = (groups, field(step, "group")) {
                    let ok = whole(group).is_some_and(|n| n >= 0 && n <= groups as i64);
                    report.check(ok, &at(path, "group"), format!("must be a whole number from 0 to {groups}"));
                }
            }
        }
        "json-get" => {
            fields.push("path");
            json_path(report, field(step, "path"), &at(path, "path"));
        }
        "timestamp-to-date" | "date-to-timestamp" => {
            fields.push("unit");
            let units: &[&str] = if op == "timestamp-to-date" { &["auto", "s", "ms"] } else { &["s", "ms"] };
            if let Some(unit) = field(step, "unit") {
                report.check(unit.as_str().is_some_and(|unit| units.contains(&unit)), &at(path, "unit"), format!("must be one of {}", units.join(", ")));
            }
        }
        _ => report.error(&at(path, "op"), "is not a known transform"),
    }
    fields
}

fn plugin_id(value: &str) -> bool {
    let builtin = value.len() <= 64
        && value.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    builtin || super::market_id(value)
}

fn command_id(value: &str) -> bool {
    value.len() <= 128
        && value.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

fn target(report: &mut Report, step: &Value, path: &str) {
    if fixed(report, field(step, "plugin"), &at(path, "plugin"), "a plugin id") {
        let plugin = field(step, "plugin").and_then(Value::as_str).unwrap_or_default();
        if report.check(plugin_id(plugin), &at(path, "plugin"), "must be a built-in plugin id or @<scope>/<name>") {
            report.check(plugin != "actions" && plugin != "@fuyu/actions", &at(path, "plugin"), "an action cannot run the actions plugin's own commands");
        }
    }
    if fixed(report, field(step, "command"), &at(path, "command"), "a command id") {
        let command = field(step, "command").and_then(Value::as_str).unwrap_or_default();
        report.check(command_id(command), &at(path, "command"), "is not a valid command id");
    }
}

fn semantic(value: &str) -> bool {
    matches!(value, "text/plain" | "text/markdown" | "url" | "file" | "files" | "image" | "json")
        || value.strip_prefix("json/").is_some_and(|rest| {
            rest.len() <= 64 && rest.bytes().next().is_some_and(|b| b.is_ascii_lowercase()) && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        })
}

fn service_name(value: &str) -> bool {
    let Some((name, version)) = value.split_once("/v") else { return false };
    let part = |part: &str| part.bytes().next().is_some_and(|b| b.is_ascii_lowercase()) && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    name.split('.').all(part) && !version.is_empty() && version.len() <= 4 && !version.starts_with('0') && version.bytes().all(|b| b.is_ascii_digit())
}

fn condition(report: &mut Report, scope: &Scope, when: Option<&Value>, path: &str) {
    let Some(when) = when.filter(|when| when.is_object()) else {
        report.error(path, "must be a condition object");
        return;
    };
    match field(when, "from") {
        Some(from) => input_ref(report, scope, from, &at(path, "from")),
        None => {
            report.check(scope.prev || scope.input, path, "condition needs an input, an earlier step with an output, or a source reference");
        }
    }
    let present = BRANCH_CONDITIONS.iter().any(|key| field(when, key).is_some());
    if !report.check(present, path, format!("must include at least one of {}", BRANCH_CONDITIONS.join(", "))) {
        return;
    }
    optional(report, scope, when, "contains", path);
    match field(when, "equals") {
        Some(Value::String(_)) => optional(report, scope, when, "equals", path),
        Some(Value::Array(_) | Value::Object(_)) => report.error(&at(path, "equals"), "must be text, number, boolean or null"),
        _ => {}
    }
    if field(when, "matches").is_some() {
        regex(report, field(when, "matches"), &at(path, "matches"));
    }
    if let Some(kind) = field(when, "kind") {
        report.check(kind.as_str().is_some_and(semantic), &at(path, "kind"), "must be a valid semantic payload type");
    }
    flag(report, when, "exists", path);
    flag(report, when, "notEmpty", path);
}

fn output(kind: &str) -> bool {
    !matches!(kind, "show" | "copy" | "paste" | "openUrl" | "note")
}

fn one(report: &mut Report, scope: &mut Scope, step: &Value, path: &str, depth: usize, count: &mut usize) -> Option<bool> {
    if !report.check(step.is_object(), path, "must be an object") {
        return None;
    }
    let kind = field(step, "type").and_then(Value::as_str).unwrap_or_default();
    let mut fields: Vec<&str> = match kind {
        "transform" => transform(report, scope, step, path),
        "show" => {
            match field(step, "text") {
                Some(value @ Value::Object(entries)) => {
                    let both = ["zh-CN", "en"].iter().all(|lang| value.get(lang).is_some_and(Value::is_string));
                    if report.check(both && entries.len() == 2, &at(path, "text"), "must be text, or zh-CN and en") {
                        ["zh-CN", "en"].iter().for_each(|lang| templated(report, scope, value.get(lang), &format!("{path}.text.{lang}"), false));
                    }
                }
                value => templated(report, scope, value, &at(path, "text"), false),
            }
            if let Some(actions) = field(step, "actions") {
                let ok = actions.as_array().is_some_and(|items| {
                    items.iter().enumerate().all(|(i, item)| item.as_str().is_some_and(|item| SHOW_ACTIONS.contains(&item)) && !items[..i].contains(item))
                });
                report.check(ok, &at(path, "actions"), "must list some of copy, paste, todo, each once");
            }
            vec!["text", "actions"]
        }
        "copy" => {
            templated(report, scope, field(step, "text"), &at(path, "text"), false);
            vec!["text"]
        }
        "paste" => {
            templated(report, scope, field(step, "text"), &at(path, "text"), false);
            flag(report, step, "enter", path);
            vec!["text", "enter"]
        }
        "openUrl" => {
            address(report, scope, step, path, url::OPEN);
            vec!["url"]
        }
        "todo" => {
            templated(report, scope, field(step, "title"), &at(path, "title"), false);
            optional(report, scope, step, "date", path);
            if let Some(date) = field(step, "date").and_then(Value::as_str)
                && !date.contains("{{")
            {
                let shape = date.len() == 10 && date.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
                report.check(shape, &at(path, "date"), "must be YYYY-MM-DD");
            }
            optional(report, scope, step, "project", path);
            optional(report, scope, step, "note", path);
            vec!["title", "date", "project", "note"]
        }
        "note" => {
            templated(report, scope, field(step, "append"), &at(path, "append"), false);
            vec!["append"]
        }
        "http" => {
            http(report, scope, step, path);
            vec!["method", "url", "headers", "body", "json", "pick", "timeoutMs"]
        }
        "ai" => {
            templated(report, scope, field(step, "text"), &at(path, "text"), false);
            let (task, prompt) = (field(step, "task"), field(step, "prompt"));
            if report.check(task.is_some() != prompt.is_some(), &at(path, "task"), "write either task or prompt") {
                if let Some(task) = task {
                    report.check(task.as_str().is_some_and(|task| AI_TASKS.contains(&task)), &at(path, "task"), "must be one of summarize, polish, grammar, translate");
                }
                if prompt.is_some() && report.check(text(prompt), &at(path, "prompt"), "must not be empty") {
                    templated(report, scope, prompt, &at(path, "prompt"), false);
                }
            }
            vec!["task", "prompt", "text"]
        }
        "command" => {
            target(report, step, path);
            if let Some(args) = field(step, "args") {
                json_template(report, scope, args, &at(path, "args"), false, 0);
            }
            if let Some(from) = field(step, "inputFrom") {
                input_ref(report, scope, from, &at(path, "inputFrom"));
            }
            vec!["plugin", "command", "args", "inputFrom"]
        }
        "run" => {
            if fixed(report, field(step, "program"), &at(path, "program"), "the program to run") {
                let program = field(step, "program").and_then(Value::as_str).unwrap_or_default();
                report.check(!program.contains(['\r', '\n', '\0']), &at(path, "program"), "must be one line");
            }
            match field(step, "args").and_then(Value::as_array).filter(|args| args.len() <= 64) {
                None => report.error(&at(path, "args"), "must be a list of at most 64 arguments"),
                Some(args) => {
                    for (i, arg) in args.iter().enumerate() {
                        let here = format!("{path}.args[{i}]");
                        if let Some(arg) = arg.as_str() {
                            report.check(!arg.contains('\0'), &here, "must not contain a NUL character");
                        }
                        templated(report, scope, Some(arg), &here, false);
                    }
                }
            }
            if field(step, "cwd").is_some() {
                fixed(report, field(step, "cwd"), &at(path, "cwd"), "a folder");
            }
            optional(report, scope, step, "stdin", path);
            integer(report, step, "timeoutMs", path, 60_000);
            vec!["program", "args", "cwd", "stdin", "timeoutMs"]
        }
        "service" => {
            if fixed(report, field(step, "service"), &at(path, "service"), "a service name") {
                let name = field(step, "service").and_then(Value::as_str).unwrap_or_default();
                report.check(service_name(name), &at(path, "service"), "must be a service name such as \"timers/v1\"");
            }
            if fixed(report, field(step, "method"), &at(path, "method"), "a method name") {
                let name = field(step, "method").and_then(Value::as_str).unwrap_or_default();
                let ok = name.len() <= 64 && name.bytes().next().is_some_and(|b| b.is_ascii_lowercase()) && name.bytes().all(|b| b.is_ascii_alphanumeric());
                report.check(ok, &at(path, "method"), "is not a valid method name");
            }
            if let Some(params) = field(step, "params") {
                json_template(report, scope, params, &at(path, "params"), false, 0);
            }
            if let Some(from) = field(step, "inputFrom") {
                input_ref(report, scope, from, &at(path, "inputFrom"));
            }
            if field(step, "pick").is_some() {
                json_path(report, field(step, "pick"), &at(path, "pick"));
            }
            integer(report, step, "timeoutMs", path, 30_000);
            vec!["service", "method", "params", "inputFrom", "pick", "timeoutMs"]
        }
        "intent" => {
            if let Some(kind) = field(step, "payloadType")
                && fixed(report, Some(kind), &at(path, "payloadType"), "a semantic payload type")
            {
                report.check(kind.as_str().is_some_and(semantic), &at(path, "payloadType"), "must be a valid semantic payload type");
            }
            if field(step, "plugin").is_some() || field(step, "command").is_some() {
                target(report, step, path);
            }
            match field(step, "inputFrom") {
                Some(from) => input_ref(report, scope, from, &at(path, "inputFrom")),
                None => {
                    report.check(field(step, "payloadType").is_some(), &at(path, "payloadType"), "write payloadType or inputFrom");
                }
            }
            ["text", "url", "path"].iter().for_each(|key| optional(report, scope, step, key, path));
            if let Some(paths) = field(step, "paths") {
                match paths.as_array().filter(|paths| (1..=64).contains(&paths.len())) {
                    None => report.error(&at(path, "paths"), "must list 1 to 64 paths"),
                    Some(paths) => paths.iter().enumerate().for_each(|(i, item)| templated(report, scope, Some(item), &format!("{path}.paths[{i}]"), false)),
                }
            }
            if let Some(data) = field(step, "data") {
                json_template(report, scope, data, &at(path, "data"), false, 0);
            }
            vec!["payloadType", "plugin", "command", "inputFrom", "text", "url", "path", "paths", "data"]
        }
        "branch" => {
            if report.check(depth < DEPTH, path, "branch steps cannot nest deeper than 3 levels") {
                condition(report, scope, field(step, "when"), &at(path, "when"));
                list(report, &mut scope.clone(), field(step, "then"), &at(path, "then"), depth + 1, count);
                if field(step, "else").is_some() {
                    list(report, &mut scope.clone(), field(step, "else"), &at(path, "else"), depth + 1, count);
                }
            }
            vec!["when", "then", "else"]
        }
        _ => {
            report.error(&at(path, "type"), "is not a known step type");
            return None;
        }
    };
    fields.extend(["id", "type"]);
    if let Some(entries) = step.as_object() {
        for key in entries.keys().filter(|key| !fields.contains(&key.as_str())) {
            report.error(&at(path, key), "is not a field this version knows");
        }
    }
    Some(output(kind))
}

pub(super) fn list(report: &mut Report, scope: &mut Scope, steps: Option<&Value>, path: &str, depth: usize, count: &mut usize) {
    let steps = steps.and_then(Value::as_array).filter(|steps| !steps.is_empty() && (depth > 0 || steps.len() <= MOST_STEPS));
    let Some(steps) = steps else {
        report.error(path, "must list 1 to 20 steps");
        return;
    };
    for (i, step) in steps.iter().enumerate() {
        *count += 1;
        if *count > MOST_STEPS {
            if *count == MOST_STEPS + 1 {
                report.error(path, "must list at most 20 steps in total");
            }
            return;
        }
        let here = format!("{path}[{i}]");
        let output = one(report, scope, step, &here, depth, count);
        if let Some(id) = step.get("id") {
            match id.as_str().filter(|id| is_name(id)) {
                Some(id) => {
                    if report.check(!scope.steps.contains_key(id), &at(&here, "id"), "is used by an earlier step") {
                        scope.steps.insert(id.to_owned(), output.unwrap_or(true));
                    }
                }
                None => report.error(&at(&here, "id"), "must be a letter then letters, digits, _ or -, at most 32"),
            }
        }
        if output == Some(true) {
            scope.prev = true;
        }
    }
}

pub(crate) fn refs_in(value: &Value, out: &mut Vec<template::Ref>) {
    match value {
        Value::String(text) => out.extend(template::refs(text)),
        Value::Array(items) => items.iter().for_each(|item| refs_in(item, out)),
        Value::Object(entries) => entries.values().for_each(|item| refs_in(item, out)),
        _ => {}
    }
}
