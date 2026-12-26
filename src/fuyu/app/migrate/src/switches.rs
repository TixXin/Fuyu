use std::collections::BTreeMap;
use std::io;

use serde_json::Value;

use crate::{files, legacy};
use crate::old::Install;
use crate::shortcuts::unquoted;

#[cfg(test)]
mod tests;

const PLUGINS: &str = "plugins-v3";
const LIST: &str = "plugins.yml";
const NOTICES: &str = "app-notices";
const BREAKS: &str = "@breaks";
const BREAK_REMINDERS: &str = "fuyu-break-reminders";

const SOURCES: [(&str, &[&str]); 57] = [
    ("@fuyu/actions", &["actions"]),
    ("@fuyu/agent-antigravity", &["agents"]),
    ("@fuyu/agent-claude", &["agents"]),
    ("@fuyu/agent-codex", &["agents"]),
    ("@fuyu/agent-copilot", &["agents"]),
    ("@fuyu/agent-cost", &["claude-usage"]),
    ("@fuyu/agent-cursor", &["agents"]),
    ("@fuyu/agent-droid", &["agents"]),
    ("@fuyu/agent-grok", &["agents"]),
    ("@fuyu/agent-history", &["@fuyu/agent-history"]),
    ("@fuyu/agent-kimi", &["agents"]),
    ("@fuyu/agent-notices", &["agents"]),
    ("@fuyu/agent-opencode", &["agents"]),
    ("@fuyu/agent-qoder", &["agents"]),
    ("@fuyu/agent-usage", &["claude-usage"]),
    ("@fuyu/agents", &["agents"]),
    ("@fuyu/ai-services", &["ai-services"]),
    ("@fuyu/ask", &["ask"]),
    ("@fuyu/bookmarks", &["@fuyu/bookmarks"]),
    ("@fuyu/calculator", &["@fuyu/calculator"]),
    ("@fuyu/calendar", &["calendar"]),
    ("@fuyu/center-pattern", &["center-pattern"]),
    ("@fuyu/clipboard-history", &["clipboard"]),
    ("@fuyu/countdown", &["@fuyu/countdown", "daily-widgets"]),
    ("@fuyu/daily-widgets", &["daily-widgets"]),
    ("@fuyu/devices", &["device-events", "peripheral-battery", "system-widgets"]),
    ("@fuyu/external-storage", &["@fuyu/external-storage"]),
    ("@fuyu/file-search", &["@fuyu/file-search"]),
    ("@fuyu/file-shelf", &["file-shelf"]),
    ("@fuyu/github-issues", &["@fuyu/github-issues"]),
    ("@fuyu/health-reminders", &["@fuyu/health-reminders", BREAKS]),
    ("@fuyu/image-host", &["@fuyu/image-host"]),
    ("@fuyu/keep-awake", &["agents"]),
    ("@fuyu/launcher", &["@fuyu/launcher"]),
    ("@fuyu/lyrics", &["music"]),
    ("@fuyu/mail", &["messages"]),
    ("@fuyu/messages", &["messages", NOTICES]),
    ("@fuyu/music", &["music"]),
    ("@fuyu/notes", &["todos"]),
    ("@fuyu/off-work-countdown", &["@fuyu/off-work-countdown"]),
    ("@fuyu/pins", &["screenshot"]),
    ("@fuyu/push", &["agents"]),
    ("@fuyu/screenshot", &["screenshot"]),
    ("@fuyu/search", &["search"]),
    ("@fuyu/snippets", &["clipboard"]),
    ("@fuyu/ssh-hosts", &["ssh-tunnel"]),
    ("@fuyu/stock", &["@fuyu/stock"]),
    ("@fuyu/system-indicators", &["system-levels", "caps-lock", "device-use"]),
    ("@fuyu/system-monitor", &["@fuyu/system-monitor", "system-widgets"]),
    ("@fuyu/teleprompter", &["@fuyu/teleprompter"]),
    ("@fuyu/terminals", &["agents"]),
    ("@fuyu/text-actions", &["text-actions", "@fuyu/selection-ask"]),
    ("@fuyu/timer", &["timer", "@fuyu/alarm", "@fuyu/pomodoro"]),
    ("@fuyu/todos", &["todos"]),
    ("@fuyu/translation", &["translation"]),
    ("@fuyu/weather", &["@fuyu/weather"]),
    ("@fuyu/world-clock", &["@fuyu/world-clock", "daily-widgets", "system-widgets"]),
];

const SETTINGS: [(&str, &str, &str, bool); 5] = [
    ("@fuyu/system-indicators", "levelPopup", "system-levels", true),
    ("@fuyu/system-indicators", "capsLock", "caps-lock", true),
    ("@fuyu/system-indicators", "deviceUseIndicator", "device-use", true),
    ("@fuyu/devices", "deviceAlerts", "device-events", true),
    ("@fuyu/system-monitor", "showOnBar", "@fuyu/system-monitor", true),
];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Switches(BTreeMap<String, bool>);

impl Switches {
    fn on(&self, old: &str) -> bool {
        self.0.get(old).copied().unwrap_or(!old.starts_with('@') && old != NOTICES)
    }

    pub fn plugins(&self) -> impl Iterator<Item = (&'static str, bool)> + '_ {
        SOURCES.iter().filter_map(|&(id, _)| Some((id, self.wanted(id)?)))
    }

    pub fn wanted(&self, plugin: &str) -> Option<bool> {
        let (_, old) = SOURCES.iter().find(|(new, _)| *new == plugin)?;
        Some(old.iter().any(|old| self.on(old)))
    }

    pub fn settings<'a>(&'a self, plugin: &'a str) -> impl Iterator<Item = (&'static str, bool)> + 'a {
        SETTINGS
            .iter()
            .filter(move |(new, _, old, usual)| *new == plugin && self.on(old) != *usual)
            .map(|(_, key, old, _)| (*key, self.on(old)))
    }
}

fn list(text: &str) -> Option<(Switches, bool)> {
    let mut all = BTreeMap::new();
    let mut intact = true;
    if text.trim_start().starts_with('[') {
        for item in serde_json::from_str::<Vec<Value>>(text).ok()? {
            let Some(id) = item["id"].as_str().filter(|id| !id.is_empty()) else {
                intact = false;
                continue;
            };
            match item.get("disabled") {
                None => { all.insert(id.to_owned(), true); }
                Some(Value::Bool(off)) => { all.insert(id.to_owned(), !off); }
                Some(_) => intact = false,
            }
        }
        return Some((Switches(all), intact));
    }
    let mut id = None;
    let mut enabled = None;
    let mut block = false;
    let mut sound = true;
    for line in text.lines().map(str::trim_end).chain(["-"]) {
        if line.is_empty() || line.trim_start().starts_with('#') || line == "---" {
            continue;
        }
        let field = if line == "-" || line.starts_with("- ") {
            if block {
                if let (Some(id), Some(on)) = (id.take(), enabled.unwrap_or(sound.then_some(true))) {
                    all.insert(id, on);
                } else {
                    intact = false;
                }
                intact &= sound;
            }
            block = true;
            sound = true;
            enabled = None;
            line[1..].trim_start()
        } else if block && line.starts_with("    ") {
            let value = line.split_once(':').map(|(_, value)| value.trim_start()).unwrap_or("");
            if value.starts_with(['"', '\'']) && unquoted(value).is_none() {
                sound = false;
            }
            continue;
        } else if block && line.starts_with("  ") {
            &line[2..]
        } else {
            intact = false;
            sound = false;
            continue;
        };
        if let Some(value) = field.strip_prefix("id:") {
            id = unquoted(value);
        } else if let Some(value) = field.strip_prefix("disabled:") {
            enabled = Some(unquoted(value).and_then(|value| match value.to_ascii_lowercase().as_str() {
                "true" => Some(false),
                "false" => Some(true),
                _ => None,
            }));
        } else if !field.is_empty() && !field.contains(':') {
            sound = false;
        }
    }
    (intact || !all.is_empty()).then_some((Switches(all), intact))
}

pub(crate) fn readable(text: &str) -> bool {
    list(text).is_some_and(|(_, intact)| intact)
}

fn parsed(text: &str) -> Option<Switches> {
    list(text).map(|(switches, _)| switches)
}

fn spare(text: &str) -> Option<Switches> {
    let value: Value = serde_json::from_str(text).ok()?;
    if value["version"] != 1 {
        return None;
    }
    let all = value["plugins"].as_object()?.iter()
        .filter_map(|(id, item)| Some((id.clone(), item["enabled"].as_bool()?))).collect();
    Some(Switches(all))
}

pub fn read(install: &Install) -> io::Result<Option<Switches>> {
    let Some(home) = install.home() else { return Ok(None) };
    let folder = home.join(PLUGINS);
    let load = |file: &str, parse: fn(&str) -> Option<Switches>| {
        files::read(&folder.join(file)).map(|bytes| bytes.and_then(|bytes| {
            parse(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}'))
        }))
    };
    let main = load(LIST, parsed);
    let backup = load("builtin-switches.json", spare);
    let mut switches = match (main, backup) {
        (Ok(Some(main)), Ok(Some(mut backup))) => {
            backup.0.extend(main.0);
            backup
        }
        (Ok(Some(one)), _) | (_, Ok(Some(one))) => one,
        (Err(error), _) | (_, Err(error)) => return Err(error),
        _ => return Ok(None),
    };
    if reminded(install) {
        switches.0.insert(BREAKS.to_owned(), true);
    }
    Ok(Some(switches))
}

fn reminded(install: &Install) -> bool {
    let found = legacy::stored(install, &[BREAK_REMINDERS.to_owned()]);
    let kept = found.values.get(BREAK_REMINDERS).and_then(|text| serde_json::from_str::<Value>(text).ok());
    kept.is_some_and(|breaks| breaks["enabled"] == true)
}
