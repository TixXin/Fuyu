use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::check::{HIGH_RISK_SERVICES, refs_in};
use crate::template::Ref;
use crate::url;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    #[default]
    None,
    Low,
    Medium,
    High,
}

impl Risk {
    pub fn key(self) -> &'static str {
        match self {
            Risk::None => "risk.none",
            Risk::Low => "risk.low",
            Risk::Medium => "risk.medium",
            Risk::High => "risk.high",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    pub key: &'static str,
    pub args: Vec<(&'static str, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub risk: Risk,
    pub domains: BTreeSet<String>,
    pub plugins: BTreeSet<String>,
    pub services: BTreeSet<String>,
    pub secrets: BTreeSet<String>,
    pub ai: bool,
    pub sentences: Vec<Sentence>,
}

fn text<'a>(step: &'a Value, key: &str) -> &'a str {
    step.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn steps<'a>(step: &'a Value, key: &str) -> &'a [Value] {
    step.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn risk_of(step: &Value) -> Risk {
    match text(step, "type") {
        "paste" | "openUrl" | "todo" | "note" => Risk::Low,
        "service" if HIGH_RISK_SERVICES.contains(&text(step, "service")) => Risk::High,
        "http" | "ai" | "command" | "service" | "intent" => Risk::Medium,
        "run" => Risk::High,
        _ => Risk::None,
    }
}

fn outputs(kind: &str) -> bool {
    !matches!(kind, "show" | "copy" | "paste" | "openUrl" | "note")
}

fn quote(arg: &str) -> String {
    if arg.is_empty() || arg.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_owned()
    }
}

pub fn command_line<'a>(program: &'a str, args: impl IntoIterator<Item = &'a str>) -> String {
    std::iter::once(program).chain(args).map(quote).collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Default)]
struct Flow {
    prev: bool,
    by_id: BTreeMap<String, bool>,
}

fn say(summary: &mut Summary, key: &'static str, args: Vec<(&'static str, String)>) {
    let sentence = Sentence { key, args };
    if !summary.sentences.contains(&sentence) {
        summary.sentences.push(sentence);
    }
}

fn describe(summary: &mut Summary, step: &Value, carries: bool, host: Option<&str>, secrets: &[String]) {
    let to = || vec![("host", host.unwrap_or_default().to_owned())];
    let command = || vec![("plugin", text(step, "plugin").to_owned()), ("command", text(step, "command").to_owned())];
    let pick = |yes: &'static str, no: &'static str| if carries { yes } else { no };
    match text(step, "type") {
        "copy" => say(summary, "does.copy", Vec::new()),
        "paste" => {
            let enter = step.get("enter").and_then(Value::as_bool) == Some(true);
            say(summary, if enter { "does.paste_enter" } else { "does.paste" }, Vec::new());
        }
        "openUrl" => match host {
            None => say(summary, "does.mail", Vec::new()),
            Some(_) => say(summary, pick("does.open_text", "does.open"), to()),
        },
        "todo" => say(summary, "does.todo", Vec::new()),
        "note" => say(summary, "does.note", Vec::new()),
        "http" => {
            say(summary, pick("does.send_text", "does.connect"), to());
            for name in secrets {
                say(summary, "does.secret", vec![("name", name.clone()), ("host", host.unwrap_or_default().to_owned())]);
            }
        }
        "ai" => say(summary, pick("does.ai_text", "does.ai"), Vec::new()),
        "command" => say(summary, pick("does.command_text", "does.command"), command()),
        "run" => {
            let args = steps(step, "args").iter().filter_map(Value::as_str);
            let mut line = command_line(text(step, "program"), args);
            if let Some(folder) = step.get("cwd").and_then(Value::as_str) {
                line = format!("{line}  ({folder})");
            }
            say(summary, "does.run", vec![("line", line)]);
        }
        "service" => {
            let args = vec![("service", text(step, "service").to_owned()), ("method", text(step, "method").to_owned())];
            say(summary, pick("does.service_text", "does.service"), args);
        }
        "intent" if !text(step, "plugin").is_empty() && !text(step, "command").is_empty() => say(summary, "does.intent_to", command()),
        "intent" => say(summary, "does.intent", Vec::new()),
        _ => {}
    }
}

fn visit(summary: &mut Summary, list: &[Value], mut flow: Flow) -> bool {
    for step in list {
        let kind = text(step, "type");
        summary.risk = summary.risk.max(risk_of(step));
        let id = step.get("id").and_then(Value::as_str);
        if kind == "branch" {
            let first = visit(summary, steps(step, "then"), flow.clone());
            let second = if step.get("else").is_some() { visit(summary, steps(step, "else"), flow.clone()) } else { flow.prev };
            flow.prev = first || second;
            if let Some(id) = id {
                flow.by_id.insert(id.to_owned(), flow.prev);
            }
            continue;
        }
        let mut refs = Vec::new();
        if let Some(entries) = step.as_object() {
            const LITERAL: &[&str] = &["id", "type", "op", "pattern", "program", "cwd", "plugin", "command", "service", "method", "pick", "path", "unit", "payloadType", "inputFrom"];
            entries.iter().filter(|(key, _)| !LITERAL.contains(&key.as_str())).for_each(|(_, value)| refs_in(value, &mut refs));
        }
        let carried = |id: &str| flow.by_id.get(id) == Some(&true);
        let from = text(step, "inputFrom");
        let carries = from == "input"
            || (from == "prev" && flow.prev)
            || from.strip_prefix("steps.").is_some_and(carried)
            || refs.iter().any(|found| match found {
                Ref::Input | Ref::Param(_) => true,
                Ref::Prev => flow.prev,
                Ref::Step(name) => carried(name),
                _ => false,
            });
        let mut secrets: Vec<String> = refs.iter().filter_map(|found| if let Ref::Secret(name) = found { Some(name.clone()) } else { None }).collect();
        secrets.sort();
        secrets.dedup();
        summary.secrets.extend(secrets.iter().cloned());
        let host = matches!(kind, "http" | "openUrl").then(|| url::target(text(step, "url"), url::OPEN).ok().and_then(|target| target.host)).flatten();
        if let Some(host) = &host {
            summary.domains.insert(host.clone());
        }
        match kind {
            "command" => {
                summary.plugins.insert(text(step, "plugin").to_owned());
            }
            "intent" if !text(step, "plugin").is_empty() => {
                summary.plugins.insert(text(step, "plugin").to_owned());
            }
            "service" => {
                summary.services.insert(text(step, "service").to_owned());
            }
            "ai" => summary.ai = true,
            _ => {}
        }
        describe(summary, step, carries, host.as_deref(), &secrets);
        if outputs(kind) {
            flow.prev = carries;
            if let Some(id) = id {
                flow.by_id.insert(id.to_owned(), carries);
            }
        }
    }
    flow.prev
}

pub fn summarize(doc: &Value) -> Summary {
    let mut summary = Summary::default();
    visit(&mut summary, steps(doc, "steps"), Flow::default());
    if summary.sentences.is_empty() {
        say(&mut summary, "does.nothing", Vec::new());
    }
    summary
}
