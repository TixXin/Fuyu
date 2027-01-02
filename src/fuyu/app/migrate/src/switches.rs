use std::collections::BTreeMap;
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{files, legacy};
use crate::old::Install;
use crate::shortcuts::unquoted;

#[cfg(test)]
mod tests;

const PLUGINS: &str = "plugins-v3";
const LIST: &str = "plugins.yml";
const NOTICES: &str = "app-notices";
const LOCAL_API: &str = "local-api";
const ROSTER: &str = "fuyu-market-plugins";
const BREAKS: &str = "@breaks";
const BREAK_REMINDERS: &str = "fuyu-break-reminders";

const SOURCES: [(&str, &[&str]); 59] = [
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
    ("@fuyu/local-api", &[LOCAL_API]),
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
    ("@fuyu/sync", &["sync"]),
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

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Switches(BTreeMap<String, bool>);

impl Switches {
    fn on(&self, old: &str) -> bool {
        self.0.get(old).copied().unwrap_or(!old.starts_with('@') && old != NOTICES && old != LOCAL_API)
    }

    pub fn plugins(&self) -> impl Iterator<Item = (&str, bool)> {
        let others = self.0.iter().filter(|(id, _)| {
            app_kernel::is_plugin_id(id) && !SOURCES.iter().any(|(known, old)| *known == id.as_str() || old.contains(&id.as_str()))
        });
        SOURCES.iter().filter_map(|&(id, _)| Some((id, self.wanted(id)?)))
            .chain(others.map(|(id, on)| (id.as_str(), *on)))
    }

    pub fn wanted(&self, plugin: &str) -> Option<bool> {
        if !app_kernel::is_plugin_id(plugin) {
            return None;
        }
        if let Some((_, old)) = SOURCES.iter().find(|(new, _)| *new == plugin) {
            if !old.iter().any(|id| self.0.contains_key(*id)) && let Some(on) = self.0.get(plugin) {
                return Some(*on);
            }
            return Some(old.iter().any(|old| self.on(old)));
        }
        self.0.get(plugin).copied()
    }

    pub fn restoration(&self) -> impl Iterator<Item = (&str, bool)> {
        self.plugins().filter(|(id, on)| {
            *on || self.0.contains_key(*id) || SOURCES.iter().any(|(plugin, old)| {
                *plugin == *id && old.iter().any(|name| self.0.contains_key(*name))
            })
        })
    }

    pub fn settings<'a>(&'a self, plugin: &'a str) -> impl Iterator<Item = (&'static str, bool)> + 'a {
        SETTINGS
            .iter()
            .filter(move |(new, _, old, usual)| *new == plugin && self.on(old) != *usual)
            .map(|(_, key, old, _)| (*key, self.on(old)))
    }
}

pub(crate) fn json_array(text: &str) -> Option<Result<Vec<Value>, ()>> {
    let mut rest = text;
    loop {
        let trimmed = rest.trim_start();
        if trimmed.starts_with('#') {
            rest = trimmed.split_once('\n').map_or("", |(_, after)| after);
        } else if let Some(after) = trimmed.strip_prefix("---")
            && after.chars().next().is_none_or(|c| matches!(c, '\n' | '\r' | ' ' | '\t'))
        {
            rest = after.split_once('\n').map_or("", |(_, after)| after);
        } else {
            rest = trimmed;
            break;
        }
    }
    if !rest.starts_with('[') {
        return None;
    }
    let mut stream = serde_json::Deserializer::from_str(rest).into_iter::<Vec<Value>>();
    let Some(Ok(items)) = stream.next() else {
        return Some(Err(()));
    };
    let tail = &rest[stream.byte_offset()..];
    let ok = tail.lines().all(|line| {
        let line = line.trim();
        line.is_empty() || line.starts_with('#') || line == "..."
    });
    Some(if ok { Ok(items) } else { Err(()) })
}

fn list(text: &str) -> Option<(Switches, bool)> {
    let mut all = BTreeMap::new();
    let mut intact = true;
    if let Some(parsed) = json_array(text) {
        for item in parsed.ok()? {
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

#[cfg(test)]
fn parsed(text: &str) -> Option<Switches> {
    list(text).map(|(switches, _)| switches)
}

fn spare(text: &str) -> Option<(Switches, bool)> {
    let value: Value = serde_json::from_str(text).ok()?;
    if value["version"] != 1 {
        return None;
    }
    let plugins = value["plugins"].as_object()?;
    let all: BTreeMap<_, _> = plugins.iter()
        .filter_map(|(id, item)| Some((id.clone(), item["enabled"].as_bool()?))).collect();
    let intact = all.len() == plugins.len();
    (intact || !all.is_empty()).then_some((Switches(all), intact))
}

fn roster(text: &str) -> Option<Switches> {
    let mut all = BTreeMap::new();
    for item in serde_json::from_str::<Vec<Value>>(text).ok()? {
        let id = item["id"].as_str()?;
        if app_kernel::is_plugin_id(id) {
            all.insert(id.to_owned(), item["enabled"].as_bool()?);
        }
    }
    Some(Switches(all))
}

pub struct Snapshot {
    pub switches: Option<Switches>,
    pub retry: bool,
}

pub fn read(install: &Install) -> io::Result<Option<Switches>> {
    snapshot(install).map(|read| read.switches)
}

pub fn snapshot(install: &Install) -> io::Result<Snapshot> {
    let mut all = Switches::default();
    let mut found = false;
    let mut trouble = None;
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid legacy plugin list");
    let mut reminded = false;
    match legacy::host_settings(install, &[ROSTER, BREAK_REMINDERS]) {
        Ok(Some(keys)) => {
            if let Some(text) = keys.get(ROSTER) {
                if let Some(plugins) = roster(text) {
                    all = plugins;
                    found = true;
                } else {
                    trouble = Some(invalid());
                }
            }
            if let Some(text) = keys.get(BREAK_REMINDERS) {
                match serde_json::from_str::<Value>(text) {
                    Ok(breaks) => reminded = breaks["enabled"] == true,
                    Err(_) => trouble = Some(invalid()),
                }
            }
        }
        Ok(None) => {}
        Err(error) => trouble = Some(error),
    }
    let settings_failed = trouble.take().is_some();
    if let Some(home) = install.home() {
        let folder = home.join(PLUGINS);
        for name in ["builtin-switches.json", LIST] {
            let bytes = match files::read(&folder.join(name)) {
                Ok(Some(bytes)) => bytes,
                Ok(None) => continue,
                Err(error) => {
                    trouble = Some(error);
                    continue;
                }
            };
            let parsed = std::str::from_utf8(&bytes).ok().and_then(|text| {
                let text = text.trim_start_matches('\u{feff}');
                if name == LIST { list(text) } else { spare(text) }
            });
            match parsed {
                Some((plugins, intact)) => {
                    all.0.extend(plugins.0);
                    found = true;
                    if !intact {
                        trouble = Some(invalid());
                    }
                }
                None => trouble = Some(invalid()),
            }
        }
    }
    if !found {
        return match trouble {
            Some(error) => Err(error),
            None => Ok(Snapshot { switches: None, retry: settings_failed }),
        };
    }
    if reminded {
        all.0.insert(BREAKS.to_owned(), true);
    }
    Ok(Snapshot { switches: Some(all), retry: settings_failed || trouble.is_some() })
}
