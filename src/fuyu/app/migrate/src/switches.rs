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

fn parsed(text: &str) -> Option<Switches> {
    let mut all = BTreeMap::new();
    let mut id: Option<String> = None;
    let mut off = false;
    let mut blocks = false;
    let mut other = false;
    for line in text.lines().map(str::trim_end).chain(["- "]) {
        let field = match line.strip_prefix("- ") {
            Some(first) => {
                if let Some(id) = id.take() {
                    all.insert(id, !off);
                }
                off = false;
                blocks |= !first.is_empty();
                first
            }
            None => match line.strip_prefix("  ") {
                Some(field) if !field.starts_with(' ') => field,
                Some(_) => continue,
                None => {
                    other |= !matches!(line, "" | "-" | "[]" | "---") && !line.starts_with('#');
                    continue;
                }
            },
        };
        if let Some(value) = field.strip_prefix("id:") {
            id = unquoted(value);
        } else if let Some(value) = field.strip_prefix("disabled:") {
            off = unquoted(value).is_some_and(|value| value.eq_ignore_ascii_case("true"));
        }
    }
    (blocks || !other).then_some(Switches(all))
}

pub fn read(install: &Install) -> io::Result<Option<Switches>> {
    let Some(home) = install.home() else { return Ok(None) };
    let list = files::read(&home.join(PLUGINS).join(LIST))?;
    let Some(mut switches) = list.and_then(|bytes| parsed(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}'))) else {
        return Ok(None);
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
