use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::model::{key, stem};

pub const MOST: usize = 16;
const PROGRAMS: [&str; 4] = [".lnk", ".url", ".exe", ".appref-ms"];
const STORE: &str = "shell:appsfolder/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Terminal,
    Files,
    Calculator,
    Settings,
}

pub const TARGETS: [Target; 4] = [Target::Terminal, Target::Files, Target::Calculator, Target::Settings];

impl Target {
    pub fn id(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Files => "files",
            Self::Calculator => "calculator",
            Self::Settings => "settings",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Terminal => "square-terminal",
            Self::Files => "folder",
            Self::Calculator => "calculator",
            Self::Settings => "settings-2",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    Program(&'static str),
    Address(&'static str),
    Home,
}

pub fn ways(target: Target, system: &str) -> Vec<Way> {
    let mac = system == "macos";
    match (target, mac) {
        (Target::Terminal, false) => vec![
            Way::Program(r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
            Way::Program("C:/Windows/System32/cmd.exe"),
        ],
        (Target::Terminal, true) => vec![Way::Program("/System/Applications/Utilities/Terminal.app")],
        (Target::Files, false) => vec![Way::Program("C:/Windows/explorer.exe")],
        (Target::Files, true) => vec![Way::Home],
        (Target::Calculator, false) => vec![
            Way::Program(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            Way::Program("C:/Windows/System32/calc.exe"),
        ],
        (Target::Calculator, true) => vec![Way::Program("/System/Applications/Calculator.app")],
        (Target::Settings, false) => vec![Way::Address("ms-settings:")],
        (Target::Settings, true) => vec![
            Way::Program("/System/Applications/System Settings.app"),
            Way::Program("/System/Applications/System Preferences.app"),
        ],
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Item {
    Builtin { builtin: Target },
    App {
        path: String,
        #[serde(default)]
        name: String,
    },
}

impl Item {
    pub fn key(&self) -> String {
        match self {
            Self::Builtin { builtin } => format!("builtin:{}", builtin.id()),
            Self::App { path, .. } => format!("path:{}", key(path)),
        }
    }
}

pub fn is_program(path: &str, system: &str) -> bool {
    let path = key(path);
    if system == "macos" {
        return path.starts_with('/') && path.ends_with(".app");
    }
    if path.starts_with(STORE) {
        return path.len() > STORE.len();
    }
    let full = path.starts_with('/') || path.get(1..3) == Some(":/");
    full && PROGRAMS.iter().any(|end| path.ends_with(end))
}

pub fn defaults() -> Vec<Item> {
    TARGETS.map(|builtin| Item::Builtin { builtin }).into()
}

pub fn tidy(items: impl IntoIterator<Item = Item>) -> Vec<Item> {
    let mut seen = BTreeSet::new();
    let fits = |item: &Item| match item {
        Item::Builtin { .. } => true,
        Item::App { path, .. } => !path.trim().is_empty() && path.len() <= 1024,
    };
    items.into_iter().filter(|item| fits(item) && seen.insert(item.key())).take(MOST).collect()
}

pub fn read_old(raw: &str) -> Option<Vec<Item>> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    if value["version"] != 1 {
        return None;
    }
    let items = value["items"].as_array()?;
    Some(tidy(items.iter().filter_map(|item| serde_json::from_value(item.clone()).ok())))
}

pub fn title(path: &str, name: &str) -> String {
    let name: String = name.trim().chars().take(80).collect();
    if name.is_empty() { stem(path).to_owned() } else { name }
}

pub fn shift(items: &mut [Item], key: &str, left: bool) {
    let Some(at) = items.iter().position(|item| item.key() == key) else { return };
    let to = if left { at.checked_sub(1) } else { (at + 1 < items.len()).then_some(at + 1) };
    if let Some(to) = to {
        items.swap(at, to);
    }
}

pub fn place(items: &mut Vec<Item>, key: &str, before: Option<&str>) {
    let Some(at) = items.iter().position(|item| item.key() == key) else { return };
    let moved = items.remove(at);
    let to = before.and_then(|before| items.iter().position(|item| item.key() == before)).unwrap_or(items.len());
    items.insert(to, moved);
}
