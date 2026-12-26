//! Hooks kept in a JSON file, such as `{"hooks":{"Stop":[{"hooks":[{"command":…}]}]}}` and its
//! near relatives. Keys keep their order and their text; only the entries at hand are rewritten.

mod files;
mod json;
mod shape;
#[cfg(test)]
mod tests;

pub use files::{check, install, uninstall};
pub use shape::{Hook, Shape};

use serde_json::{Value, value::RawValue};

use self::json::Object;
use crate::files::Found;

const OLD_MARK: &str = "fuyu-agent-";
const SPOKEN_IN: [&str; 3] = ["command", "bash", "powershell"];

/// What one agent's file is to hold.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// The events are under a `hooks` key; otherwise the whole file is the events.
    pub nested: bool,
    /// An entry is a hook itself, not a group with a `hooks` list.
    pub flat: bool,
    /// Keys a nested file has to have beside `hooks`, such as `version`.
    pub defaults: Vec<(&'static str, Value)>,
    /// The relay program, with forward slashes; a command with it is one of ours.
    pub program: String,
    /// The agent's name in the hook commands.
    pub agent: &'static str,
    /// The relay channels its commands use.
    pub channels: &'static [&'static str],
    /// The commands that would be written now.
    pub commands: Vec<String>,
    /// The event and the entry of every hook to write; none only takes old ones out.
    pub wanted: Vec<(&'static str, Value)>,
}

impl Plan {
    fn named(&self, hook: &Value) -> bool {
        !self.program.is_empty() && spoken(hook).any(|command| command.contains(&self.program))
    }

    fn written(&self, hook: &Value) -> bool {
        spoken(hook).any(|command| self.commands.iter().any(|one| one == command))
    }

    fn relayed(&self, hook: &Value) -> bool {
        spoken(hook).any(|command| {
            let command = command.replace('\\', "/");
            command.contains("/bin/fuyu")
                && self.channels.iter().any(|channel| command.contains(&format!(" relay {channel} {}", self.agent)))
        })
    }

    fn hooks<'a>(&self, entry: &'a Value) -> Vec<&'a Value> {
        if self.flat { vec![entry] } else { entry["hooks"].as_array().into_iter().flatten().collect() }
    }

    fn under(&self, event: &str) -> Vec<String> {
        if self.nested { vec!["hooks".to_owned()] } else { vec![event.to_owned()] }
    }

    fn list(&self, event: &str) -> Vec<String> {
        if self.nested { vec!["hooks".to_owned(), event.to_owned()] } else { vec![event.to_owned()] }
    }

    fn cuts(&self) -> Vec<(Vec<String>, String)> {
        if self.nested {
            return self.commands.iter().map(|command| (self.under(""), command.clone())).collect();
        }
        let wanted = self.wanted.iter();
        wanted
            .flat_map(|(event, entry)| {
                self.hooks(entry).into_iter().flat_map(spoken).map(move |command| (self.under(event), command.to_owned()))
            })
            .collect()
    }
}

fn spoken(hook: &Value) -> impl Iterator<Item = &str> {
    SPOKEN_IN.iter().filter_map(move |key| hook[*key].as_str())
}

fn old(hook: &Value) -> bool {
    spoken(hook).any(|command| command.contains(OLD_MARK))
}

struct Settings {
    top: Object,
    events: Object,
    nested: bool,
    crlf: bool,
    bom: bool,
}

impl Settings {
    fn parse(content: &str, nested: bool) -> Result<Self, String> {
        let crlf = content.contains("\r\n");
        let bom = content.starts_with('\u{feff}');
        let content = content.trim_start_matches('\u{feff}');
        let mut top = if content.trim().is_empty() { Object::default() } else { Object::parse(content)? };
        let events = if !nested {
            std::mem::take(&mut top)
        } else if let Some(hooks) = top.get("hooks") {
            Object::parse(hooks.get())?
        } else {
            Object::default()
        };
        Ok(Self { top, events, nested, crlf, bom })
    }

    fn depth(&self) -> usize {
        if self.nested { 2 } else { 1 }
    }

    fn entries(&self, event: &str) -> Result<Vec<Box<RawValue>>, String> {
        self.events.get(event).map_or(Ok(Vec::new()), json::list)
    }

    fn set_entries(&mut self, event: &str, entries: &[Box<RawValue>]) -> Result<(), String> {
        if entries.is_empty() {
            self.events.remove(event);
        } else {
            let depth = self.depth();
            self.events.set(event, json::raw(json::write_list(entries, depth))?);
        }
        Ok(())
    }

    fn write(mut self) -> Result<String, String> {
        let written = if !self.nested {
            self.events.write(0)
        } else {
            if self.events.0.is_empty() {
                self.top.remove("hooks");
            } else {
                self.top.set("hooks", json::raw(self.events.write(1))?);
            }
            self.top.write(0)
        };
        let mark = if self.bom { "\u{feff}" } else { "" };
        let written = format!("{mark}{written}\n");
        Ok(if self.crlf { written.replace("\r\n", "\n").replace('\n', "\r\n") } else { written })
    }

    fn event_names(&self) -> Vec<String> {
        let listed = |value: &RawValue| self.nested || value.get().trim_start().starts_with('[');
        self.events.0.iter().filter(|(_, value)| listed(value)).map(|(name, _)| name.clone()).collect()
    }
}

/// What the text of the file says about the hooks.
pub fn inspect(content: &str, plan: &Plan) -> Found {
    let Ok(settings) = Settings::parse(content, plan.nested) else { return Found::Broken };
    let mut ours = 0;
    let mut stale = false;
    let mut elsewhere = false;
    for event in settings.event_names() {
        let Ok(entries) = settings.entries(&event) else { return Found::Broken };
        for raw in entries {
            let Ok(entry) = serde_json::from_str::<Value>(raw.get()) else { continue };
            for hook in plan.hooks(&entry) {
                if old(hook) {
                    stale = true;
                } else if plan.named(hook) || plan.written(hook) {
                    ours += 1;
                } else if plan.relayed(hook) {
                    elsewhere = true;
                }
            }
        }
    }
    match (stale, ours) {
        (true, _) => Found::Old,
        (false, _) if elsewhere => Found::Partial,
        (false, 0) => Found::Missing,
        (false, found) if found >= plan.wanted.len() => Found::Ours,
        _ => Found::Partial,
    }
}

struct Installed {
    content: String,
    replaced: Vec<(String, String)>,
    added: Vec<&'static str>,
}

fn split(plan: &Plan, raw: &RawValue, depth: usize, take: impl Fn(&Value) -> bool) -> (Option<Box<RawValue>>, Option<Value>) {
    let kept_whole = (Some(raw.to_owned()), None);
    let Ok(mut entry) = serde_json::from_str::<Value>(raw.get()) else { return kept_whole };
    if plan.flat {
        return if take(&entry) { (None, Some(entry)) } else { kept_whole };
    }
    let Some(hooks) = entry.get("hooks").and_then(Value::as_array) else { return kept_whole };
    let (taken, kept): (Vec<Value>, Vec<Value>) = hooks.iter().cloned().partition(|hook| take(hook));
    if taken.is_empty() {
        return kept_whole;
    }
    let left = (!kept.is_empty())
        .then(|| {
            entry["hooks"] = Value::Array(kept);
            json::fresh(&entry, depth).ok()
        })
        .flatten();
    entry["hooks"] = Value::Array(taken);
    (left, Some(entry))
}

fn planned(content: &str, plan: &Plan) -> Result<Installed, String> {
    let mut settings = Settings::parse(content, plan.nested)?;
    let mut replaced = Vec::new();
    let depth = settings.depth() + 1;
    for event in settings.event_names() {
        let mut kept = Vec::new();
        for raw in settings.entries(&event)? {
            let ours = |hook: &Value| old(hook) || plan.named(hook) || plan.written(hook) || plan.relayed(hook);
            let (left, taken) = split(plan, &raw, depth, ours);
            kept.extend(left);
            let Some(mut taken) = taken else { continue };
            let was_old = if plan.flat {
                old(&taken)
            } else {
                taken["hooks"].as_array_mut().is_some_and(|hooks| {
                    hooks.retain(old);
                    !hooks.is_empty()
                })
            };
            if was_old {
                replaced.push((event.clone(), taken.to_string()));
            }
        }
        settings.set_entries(&event, &kept)?;
    }
    let mut added = Vec::new();
    if plan.nested && !plan.wanted.is_empty() {
        for (key, value) in &plan.defaults {
            if settings.top.get(key).is_none() {
                settings.top.set(key, json::fresh(value, 1)?);
                added.push(*key);
            }
        }
    }
    for (event, entry) in &plan.wanted {
        let mut entries = settings.entries(event)?;
        entries.push(json::fresh(entry, depth)?);
        settings.set_entries(event, &entries)?;
    }
    Ok(Installed { content: settings.write()?, replaced, added })
}

/// The commands of ours that are still in the file, each with where to cut it out.
fn left(content: &str, plan: &Plan) -> Result<Vec<(Vec<String>, String)>, String> {
    let settings = Settings::parse(content, plan.nested)?;
    let mut found: Vec<(Vec<String>, String)> = Vec::new();
    for event in settings.event_names() {
        for raw in settings.entries(&event)? {
            let Ok(entry) = serde_json::from_str::<Value>(raw.get()) else { continue };
            let ours = plan.hooks(&entry).into_iter().filter(|hook| plan.named(hook) || plan.relayed(hook));
            for command in ours.flat_map(spoken) {
                let spot = (plan.under(&event), command.to_owned());
                if !found.contains(&spot) {
                    found.push(spot);
                }
            }
        }
    }
    Ok(found)
}
