mod guard;

pub use guard::{KeyError, KeyOutcome, KeySnapshot};

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
    path::PathBuf,
    sync::Arc,
};

use fuyu_api::Command;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::paper::{Loaded, Paper, Written};

#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub plugin: Arc<str>,
    pub command: Command,
    pub key: Option<String>,
    pub holds_key: bool,
    pub on_win_v: bool,
}

struct Resolved {
    rows: Vec<Listed>,
    held: HashMap<String, usize>,
}

impl Resolved {
    fn holder(&self, key: &str) -> Option<&Listed> {
        let index = self.held.get(&same_key(key)?)?;
        self.rows.get(*index)
    }

    fn plugin_rows(&self, own: usize) -> impl Iterator<Item = (usize, &Listed)> {
        self.rows[own..]
            .chunk_by(|a, b| a.plugin == b.plugin)
            .flat_map(|group| group.iter().enumerate())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brought {
    pub plugin: &'static str,
    pub command: &'static str,
    pub key: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Set {
    #[serde(default)]
    keys: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    chosen: BTreeMap<String, (String, String)>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    moved: BTreeSet<String>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Written for Set {
    fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }
}

impl Set {
    fn override_key(&self, plugin: &str, command: &str) -> Option<&str> {
        self.keys.get(plugin)?.get(command).map(String::as_str)
    }

    fn preferred(&self, rows: &[Listed]) -> HashMap<String, usize> {
        let mut preferred = HashMap::new();
        if self.chosen.is_empty() {
            return preferred;
        }
        let bindings: HashMap<_, _> = rows
            .iter()
            .enumerate()
            .filter_map(|(at, row)| {
                let key = same_key(row.key.as_deref()?)?;
                Some(((row.plugin.as_ref(), row.command.id.as_str(), key), at))
            })
            .collect();
        for (written, (plugin, command)) in &self.chosen {
            let Some(key) = same_key(written) else { continue };
            let binding = (plugin.as_str(), command.as_str(), key);
            let Some(&at) = bindings.get(&binding) else { continue };
            let key = binding.2;
            if key == *written {
                preferred.insert(key, at);
            } else {
                preferred.entry(key).or_insert(at);
            }
        }
        preferred
    }

    fn assign(&mut self, plugin: &str, command: &str, key: Option<&str>) {
        let of = self.keys.entry(plugin.to_owned()).or_default();
        match key {
            Some(key) => drop(of.insert(command.to_owned(), key.to_owned())),
            None => drop(of.remove(command)),
        }
        if of.is_empty() {
            self.keys.remove(plugin);
        }
    }
}

fn mark(plugin: &str, command: &str) -> String {
    format!("{plugin} {command}")
}

fn on_this_system(mut command: Command, mac: bool) -> Command {
    let mac_key = command.mac_key.take().filter(|_| mac);
    command.key = mac_key.or(command.key);
    command
}

#[derive(Default)]
pub(crate) struct Keys {
    paper: Paper,
    set: Set,
    usual: Option<fn(&str) -> String>,
    revisions: HashMap<(Arc<str>, String), Arc<()>>,
}

fn modifier(part: &str) -> Option<usize> {
    Some(match part {
        "ctrl" | "control" => 0,
        "alt" | "option" => 1,
        "shift" => 2,
        "win" | "windows" | "meta" | "cmd" | "command" | "super" => 3,
        _ => return None,
    })
}

fn main_key(key: String) -> String {
    if let Some(number) = key.strip_prefix("f0").and_then(|rest| rest.parse::<u32>().ok())
        && (1..=24).contains(&number)
    {
        return format!("f{number}");
    }
    let name = match key.as_str() {
        "escape" => "esc",
        "return" => "enter",
        "del" => "delete",
        "ins" => "insert",
        "page up" => "pageup",
        "page down" => "pagedown",
        "arrowup" => "up",
        "arrowdown" => "down",
        "arrowleft" => "left",
        "arrowright" => "right",
        "print screen" | "prtsc" | "prtscr" | "snapshot" => "printscreen",
        "pausebreak" => "pause",
        _ => return key,
    };
    name.to_owned()
}

pub fn same_key(key: &str) -> Option<String> {
    let mut held = [false; 4];
    let mut last = None;
    for part in key.split('+').map(|part| part.trim().to_lowercase()) {
        match modifier(&part) {
            Some(at) => held[at] = true,
            None if part.is_empty() || last.is_some() => return None,
            None => last = Some(part),
        }
    }
    let names = ["ctrl", "alt", "shift", "win"];
    let on = names.iter().zip(held).filter(|(_, held)| *held);
    let mut parts: Vec<String> = on.map(|(name, _)| (*name).to_owned()).collect();
    parts.push(main_key(last?));
    Some(parts.join("+"))
}

impl Keys {
    pub fn load(path: PathBuf) -> (Self, Loaded) {
        let (paper, set, loaded) = Paper::open(path);
        let keys = Self { paper, set, ..Self::default() };
        (keys, loaded)
    }

    pub fn usual(&mut self, usual: fn(&str) -> String) {
        self.usual = Some(usual);
    }

    fn change(&mut self, change: impl FnOnce(&mut Set)) -> io::Result<()> {
        let mut next = self.set.clone();
        change(&mut next);
        self.paper.save(&serde_json::to_vec_pretty(&next)?)?;
        self.revisions.retain(|(plugin, command), revision| {
            Arc::weak_count(revision) > 0
                && self.set.override_key(plugin, command) == next.override_key(plugin, command)
        });
        self.set = next;
        Ok(())
    }

    pub fn set(&mut self, plugin: &str, command: &str, key: Option<&str>) -> io::Result<()> {
        self.change(|set| {
            set.assign(plugin, command, key);
            set.keys.retain(|_, of| !of.is_empty());
        })
    }

    pub fn brought(&self, plugin: &str, command: &str) -> bool {
        self.set.moved.contains(&mark(plugin, command))
    }

    pub fn bring(&mut self, old: &[Brought]) -> io::Result<usize> {
        let new: Vec<&Brought> = old.iter().filter(|one| !self.brought(one.plugin, one.command)).collect();
        if new.is_empty() {
            return Ok(0);
        }
        let mut moved = 0;
        self.change(|set| {
            for one in &new {
                let Some(key) = &one.key else { continue };
                let of = set.keys.entry(one.plugin.to_owned()).or_default();
                if !of.contains_key(one.command) {
                    of.insert(one.command.to_owned(), key.clone());
                    moved += 1;
                }
            }
            set.moved.extend(new.iter().map(|one| mark(one.plugin, one.command)));
        })?;
        Ok(moved)
    }

    pub fn forget(&mut self, plugin: &str) -> io::Result<()> {
        let known = self.set.keys.contains_key(plugin)
            || self.set.chosen.values().any(|(of, _)| of == plugin);
        if !known {
            return Ok(());
        }
        self.change(|set| {
            set.keys.remove(plugin);
            set.chosen.retain(|_, (of, _)| of != plugin);
        })
    }

    pub fn choose(&mut self, key: String, plugin: &str, command: &str) -> io::Result<()> {
        self.change(|set| {
            set.chosen
                .insert(key, (plugin.to_owned(), command.to_owned()));
        })
    }

    pub fn list(&self, commands: impl Iterator<Item = (Arc<str>, Command)>) -> Vec<Listed> {
        self.resolve(commands).rows
    }

    fn resolve(&self, commands: impl Iterator<Item = (Arc<str>, Command)>) -> Resolved {
        let mut all: Vec<Listed> = commands
            .map(|(plugin, command)| {
                let mut command = on_this_system(command, cfg!(target_os = "macos"));
                if let Some(usual) = self.usual {
                    command.key = command.key.as_deref().map(usual);
                }
                let set = self.set.override_key(&plugin, &command.id);
                Listed {
                    key: set.or(command.key.as_deref()).map(str::to_owned),
                    plugin,
                    command,
                    holds_key: false,
                    on_win_v: false,
                }
            })
            .collect();
        let mut held = self.set.preferred(&all);
        for (at, listed) in all.iter_mut().enumerate() {
            if let Some(key) = listed.key.as_deref().and_then(same_key) {
                held.entry(key).or_insert(at);
            } else {
                listed.key = None;
            }
        }
        for &at in held.values() {
            all[at].holds_key = true;
        }
        Resolved { rows: all, held }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn command(id: &str, key: &str) -> (Arc<str>, Command) {
        let words = json!({ "zh": "甲", "en": "A" });
        let command = json!({ "id": id, "title": words, "key": key });
        ("@a/x".into(), serde_json::from_value(command).unwrap())
    }

    fn holds(keys: &Keys) -> Vec<(String, Option<String>, bool)> {
        let commands = [
            command("one", "Ctrl+Alt+K"),
            command("two", "alt + ctrl + k"),
            command("odd", "K+L"),
        ];
        let all = keys.list(commands.into_iter()).into_iter();
        all.map(|listed| (listed.command.id, listed.key, listed.holds_key))
            .collect()
    }

    #[test]
    fn a_key_is_the_same_however_it_is_written() {
        assert_eq!(same_key("Shift+Control+A"), same_key("ctrl + shift + a"));
        assert_eq!(same_key("Cmd+F5"), Some("win+f5".into()));
        for odd in ["", "Ctrl", "A+B", "Ctrl++"] {
            assert_eq!(same_key(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_mac_key_is_the_usual_one_on_a_mac_only() {
        let written = |mac_key: Option<&str>, mac| {
            let (_, mut command) = command("one", "Ctrl+Alt+K");
            command.mac_key = mac_key.map(str::to_owned);
            let made = on_this_system(command, mac);
            (made.key, made.mac_key)
        };
        let old = Some("Ctrl+Alt+Cmd+Space");
        let on = |key: &str| (Some(key.to_owned()), None);
        assert_eq!(written(old, true), on("Ctrl+Alt+Cmd+Space"));
        assert_eq!(written(old, false), on("Ctrl+Alt+K"));
        assert_eq!(written(None, true), on("Ctrl+Alt+K"));
    }

    #[test]
    fn two_commands_never_hold_one_key() {
        let home = tempfile::tempdir().unwrap();
        let (mut keys, _) = Keys::load(home.path().join("keys.json"));
        let on = |id: &str, key: &str, held| (id.to_owned(), Some(key.to_owned()), held);
        let odd = ("odd".to_owned(), None, false);
        let (one, two) = ("Ctrl+Alt+K", "alt + ctrl + k");
        assert_eq!(
            holds(&keys),
            [on("one", one, true), on("two", two, false), odd.clone()]
        );
        keys.choose(same_key(one).unwrap(), "@a/x", "two").unwrap();
        assert_eq!(
            holds(&keys),
            [on("one", one, false), on("two", two, true), odd.clone()]
        );
        keys.set("@a/x", "two", Some("")).unwrap();
        let (keys, _) = Keys::load(home.path().join("keys.json"));
        assert_eq!(
            holds(&keys),
            [on("one", one, true), ("two".into(), None, false), odd]
        );
    }

    #[test]
    fn only_a_usual_key_is_moved() {
        let home = tempfile::tempdir().unwrap();
        let (mut keys, _) = Keys::load(home.path().join("keys.json"));
        keys.usual(|key| format!("Shift+{key}"));
        keys.set("@a/x", "one", Some("Ctrl+K")).unwrap();
        let commands = ["one", "two", "three"].map(|id| command(id, "Ctrl+K"));
        let all = keys.list(commands.into_iter()).into_iter();
        let all: Vec<_> = all
            .map(|listed| (listed.key, listed.command.key, listed.holds_key))
            .collect();
        let moved = || Some("Shift+Ctrl+K".to_owned());
        let own = Some("Ctrl+K".to_owned());
        assert_eq!(
            all,
            [
                (own, moved(), true),
                (moved(), moved(), true),
                (moved(), moved(), false)
            ]
        );
    }
}
