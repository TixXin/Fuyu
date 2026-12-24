use serde::{Deserialize, Serialize};
use serde_json::{Value, json, value::RawValue};

use crate::json::{self, Object};

const OLD_MARK: &str = "fuyu-agent-";
const NOTIFICATIONS: &str = "permission_prompt|elicitation_dialog|agent_needs_input";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Commands {
    pub status: String,
    pub approval: String,
    pub ask: String,
    pub bash: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Found {
    #[default]
    Unknown,
    Missing,
    Ours,
    Partial,
    Old,
    Broken,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replaced {
    pub event: String,
    pub entry: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Status,
    Approval,
    Ask,
}

const WANTED: [(&str, Option<&str>, Line, bool); 15] = [
    ("SessionStart", None, Line::Status, true),
    ("SessionEnd", None, Line::Status, false),
    ("UserPromptSubmit", None, Line::Status, false),
    ("PreToolUse", Some("*"), Line::Status, false),
    ("PreToolUse", Some("AskUserQuestion"), Line::Ask, false),
    ("PermissionRequest", None, Line::Approval, false),
    ("PostToolUse", None, Line::Status, true),
    ("PostToolUseFailure", None, Line::Status, true),
    ("PermissionDenied", None, Line::Status, true),
    ("Notification", Some(NOTIFICATIONS), Line::Status, false),
    ("PreCompact", None, Line::Status, false),
    ("PostCompact", None, Line::Status, false),
    ("Stop", None, Line::Status, false),
    ("StopFailure", None, Line::Status, false),
    ("SubagentStop", None, Line::Status, true),
];

pub const HOOKS: usize = WANTED.len();

fn entry(commands: &Commands, matcher: Option<&str>, line: Line, background: bool) -> Value {
    let (command, timeout) = match line {
        Line::Status => (&commands.status, 10),
        Line::Approval => (&commands.approval, 150),
        Line::Ask => (&commands.ask, 150),
    };
    let mut hook = json!({ "type": "command", "command": command, "timeout": timeout });
    if commands.bash {
        hook["shell"] = json!("bash");
    }
    if background {
        hook["async"] = json!(true);
    }
    let mut entry = json!({ "hooks": [hook] });
    if let Some(matcher) = matcher {
        entry["matcher"] = json!(matcher);
    }
    entry
}

struct Settings {
    top: Object,
    events: Object,
    crlf: bool,
}

impl Settings {
    fn parse(content: &str) -> Result<Self, String> {
        let crlf = content.contains("\r\n");
        let content = content.trim_start_matches('\u{feff}');
        let top = if content.trim().is_empty() { Object::default() } else { Object::parse(content)? };
        let events = match top.get("hooks") {
            Some(hooks) => Object::parse(hooks.get())?,
            None => Object::default(),
        };
        Ok(Self { top, events, crlf })
    }

    fn entries(&self, event: &str) -> Result<Vec<Box<RawValue>>, String> {
        self.events.get(event).map_or(Ok(Vec::new()), json::list)
    }

    fn set_entries(&mut self, event: &str, entries: &[Box<RawValue>]) -> Result<(), String> {
        if entries.is_empty() {
            self.events.remove(event);
        } else {
            self.events.set(event, json::raw(json::write_list(entries, 2))?);
        }
        Ok(())
    }

    fn write(mut self) -> Result<String, String> {
        if self.events.0.is_empty() {
            self.top.remove("hooks");
        } else {
            self.top.set("hooks", json::raw(self.events.write(1))?);
        }
        let written = format!("{}\n", self.top.write(0));
        Ok(if self.crlf { written.replace("\r\n", "\n").replace('\n', "\r\n") } else { written })
    }

    fn event_names(&self) -> Vec<String> {
        self.events.0.iter().map(|(name, _)| name.clone()).collect()
    }
}

fn mine(hook: &Value, program: &str) -> bool {
    !program.is_empty() && hook["command"].as_str().is_some_and(|command| command.contains(program))
}

fn moved(hook: &Value, program: &str) -> bool {
    !mine(hook, program)
        && hook["command"].as_str().is_some_and(|command| {
            command.contains("/bin/fuyu")
                && ["status", "approval", "ask"].iter().any(|channel| command.contains(&format!(" relay {channel} claudeCode")))
        })
}

fn old(hook: &Value) -> bool {
    hook.to_string().contains(OLD_MARK)
}

fn split(raw: &RawValue, take: impl Fn(&Value) -> bool) -> (Option<Box<RawValue>>, Option<Value>) {
    let Ok(mut entry) = serde_json::from_str::<Value>(raw.get()) else { return (Some(raw.to_owned()), None) };
    let Some(hooks) = entry.get("hooks").and_then(Value::as_array) else { return (Some(raw.to_owned()), None) };
    let (taken, kept): (Vec<Value>, Vec<Value>) = hooks.iter().cloned().partition(|hook| take(hook));
    if taken.is_empty() {
        return (Some(raw.to_owned()), None);
    }
    let left = (!kept.is_empty())
        .then(|| {
            entry["hooks"] = Value::Array(kept);
            json::fresh(&entry, 3).ok()
        })
        .flatten();
    entry["hooks"] = Value::Array(taken);
    (left, Some(entry))
}

pub fn inspect(content: &str, program: &str) -> Found {
    let Ok(settings) = Settings::parse(content) else { return Found::Broken };
    let mut ours = 0;
    let mut stale = false;
    let mut elsewhere = false;
    for event in settings.event_names() {
        let Ok(entries) = settings.entries(&event) else { return Found::Broken };
        for raw in entries {
            let Ok(entry) = serde_json::from_str::<Value>(raw.get()) else { continue };
            for hook in entry["hooks"].as_array().into_iter().flatten() {
                if old(hook) {
                    stale = true;
                } else if mine(hook, program) {
                    ours += 1;
                } else if moved(hook, program) {
                    elsewhere = true;
                }
            }
        }
    }
    match (stale, ours) {
        (true, _) => Found::Old,
        (false, _) if elsewhere => Found::Partial,
        (false, 0) => Found::Missing,
        (false, found) if found >= HOOKS => Found::Ours,
        _ => Found::Partial,
    }
}

pub struct Installed {
    pub content: String,
    pub replaced: Vec<Replaced>,
}

pub fn install(content: &str, program: &str, commands: &Commands) -> Result<Installed, String> {
    let mut settings = Settings::parse(content)?;
    let mut replaced = Vec::new();
    for event in settings.event_names() {
        let mut kept = Vec::new();
        for raw in settings.entries(&event)? {
            let (left, taken) = split(&raw, |hook| old(hook) || mine(hook, program) || moved(hook, program));
            kept.extend(left);
            if let Some(mut taken) = taken
                && let Some(hooks) = taken["hooks"].as_array_mut()
            {
                hooks.retain(old);
                if !hooks.is_empty() {
                    replaced.push(Replaced { event: event.clone(), entry: taken.to_string() });
                }
            }
        }
        settings.set_entries(&event, &kept)?;
    }
    for (event, matcher, line, background) in WANTED {
        let mut entries = settings.entries(event)?;
        entries.push(json::fresh(&entry(commands, matcher, line, background), 3)?);
        settings.set_entries(event, &entries)?;
    }
    Ok(Installed { content: settings.write()?, replaced })
}

pub fn uninstall(content: &str, program: &str, restore: &[Replaced]) -> Result<Option<String>, String> {
    let mut settings = Settings::parse(content)?;
    let mut changed = false;
    for event in settings.event_names() {
        let mut kept = Vec::new();
        let mut taken_here = false;
        for raw in settings.entries(&event)? {
            let (left, taken) = split(&raw, |hook| mine(hook, program) || moved(hook, program));
            taken_here |= taken.is_some();
            kept.extend(left);
        }
        if taken_here {
            settings.set_entries(&event, &kept)?;
            changed = true;
        }
    }
    for one in restore {
        let mut entries = settings.entries(&one.event)?;
        let value: Value = serde_json::from_str(&one.entry).map_err(|error| error.to_string())?;
        let there = entries.iter().any(|raw| serde_json::from_str::<Value>(raw.get()).is_ok_and(|have| have == value));
        if !there {
            entries.push(json::fresh(&value, 3)?);
            settings.set_entries(&one.event, &entries)?;
            changed = true;
        }
    }
    changed.then(|| settings.write()).transpose()
}

pub fn same(one: &str, other: &str) -> bool {
    let read = |content: &str| {
        let content = content.trim_start_matches('\u{feff}');
        serde_json::from_str::<Value>(if content.trim().is_empty() { "{}" } else { content }).ok()
    };
    read(one).zip(read(other)).is_some_and(|(one, other)| one == other)
}
