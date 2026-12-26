use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use app_kernel::{Brought, Kernel, same_key};
use rusqlite::Connection;
use serde_json::Value;

use crate::old::Install;
use crate::weblocal::Scratch;
use crate::{files, legacy};

#[cfg(test)]
mod tests;

const TRANSLATION: &str = "fuyu-translation-settings";
const SCREENSHOT: &str = "fuyu-screenshot-settings";
const PLUGINS: &str = "plugins-v3";
const LIST: &str = "plugins.yml";
const OVERRIDES: &str = "keybindings.json";
const DATABASE: &str = "clipboard-history.db";
const HISTORY: &str = "clipboard-history.json";
const SETTINGS: &str = "fuyu-settings";
const LONGEST: usize = 64;

#[derive(Clone, Copy)]
enum At {
    Stored(&'static str, &'static str),
    Picked(&'static str, &'static str),
    Config(&'static str, &'static str),
    Override(&'static [&'static str], &'static str),
    Clipboard,
}

struct Row {
    at: At,
    plugin: &'static str,
    command: &'static str,
    usual: &'static [&'static str],
}

const fn row(at: At, plugin: &'static str, command: &'static str, usual: &'static [&'static str]) -> Row {
    Row { at, plugin, command, usual }
}

const fn shot(pointer: &'static str, command: &'static str, usual: &'static [&'static str]) -> Row {
    row(At::Stored(SCREENSHOT, pointer), "@fuyu/screenshot", command, usual)
}

const TABLE: [Row; 22] = [
    row(At::Stored(TRANSLATION, "/shortcut"), "@fuyu/translation", "open", &["Ctrl+Shift+F", "Alt+Space", "Alt+C"]),
    row(At::Stored(TRANSLATION, "/selectionShortcut"), "@fuyu/translation", "selection", &["Ctrl+Alt+T"]),
    row(At::Stored(SCREENSHOT, "/shortcuts/translate"), "@fuyu/translation", "region", &["Ctrl+Shift+4"]),
    shot("/shortcuts/region", "region", &["Ctrl+Shift+1"]),
    shot("/shortcuts/copy", "copy", &["Ctrl+Shift+2"]),
    shot("/shortcuts/text", "text", &["Ctrl+Shift+3"]),
    shot("/shortcuts/long", "long", &["Ctrl+Shift+5"]),
    shot("/shortcuts/fullscreen", "fullscreen", &["Ctrl+Shift+7"]),
    shot("/shortcuts/last", "last", &[""]),
    shot("/shortcuts/delayed", "delayed", &[""]),
    row(At::Stored(SCREENSHOT, "/shortcuts/pins"), "@fuyu/pins", "toggle", &[""]),
    row(At::Clipboard, "@fuyu/clipboard-history", "open", &["Ctrl+Shift+W", "Shift+Win+V", "Ctrl+X"]),
    row(At::Config("timer", "shortcut"), "@fuyu/timer", "open", &["Ctrl+Alt+K"]),
    row(At::Config("todos", "quickAddShortcut"), "@fuyu/todos", "add", &[""]),
    row(At::Config("calendar", "joinShortcut"), "@fuyu/calendar", "join", &[""]),
    row(At::Override(&["search"], "open"), "@fuyu/search", "open", &["Ctrl+Alt+Space", "Ctrl+Alt+Win+Space"]),
    row(At::Override(&["@fuyu/file-search", "file-search"], "open"), "@fuyu/file-search", "open", &["Ctrl+Alt+F"]),
    row(At::Override(&["github-issues", "@fuyu/github-issues"], "refresh"), "@fuyu/github-issues", "refresh", &[""]),
    row(At::Override(&["text-actions", "@fuyu/text-actions"], "open"), "@fuyu/text-actions", "open", &["Alt+Shift+S"]),
    row(At::Override(&["@fuyu/selection-ask", "selection-ask"], "ask"), "@fuyu/text-actions", "explain", &["Ctrl+Alt+D"]),
    row(At::Stored(SETTINGS, "/islandExpandShortcut"), "fuyu", "open-island", &[""]),
    row(At::Picked("/islandLayerShortcut", "/islandLayerShortcutChosen"), "fuyu", "island-layer", &[""]),
];

#[derive(Debug, Default)]
struct Sources {
    stored: BTreeMap<String, Value>,
    config: String,
    overrides: Value,
    clipboard: Option<Value>,
}

fn chosen(sources: &Sources) -> Vec<Brought> {
    TABLE
        .iter()
        .filter(|row| !matches!(row.at, At::Clipboard) || sources.clipboard.is_some())
        .map(|row| Brought { plugin: row.plugin, command: row.command, key: changed(row, sources) })
        .collect()
}

fn changed(row: &Row, sources: &Sources) -> Option<String> {
    let found = match row.at {
        At::Stored(key, pointer) => sources.stored.get(key)?.pointer(pointer)?.as_str()?.to_owned(),
        At::Picked(pointer, flag) => {
            let settings = sources.stored.get(SETTINGS)?;
            settings.pointer(flag)?.as_bool().filter(|picked| *picked)?;
            settings.pointer(pointer)?.as_str()?.to_owned()
        }
        At::Config(plugin, key) => configured(&sources.config, plugin, key)?,
        At::Override(plugins, command) => {
            plugins.iter().find_map(|plugin| sources.overrides.get(plugin)?.get(command)?.as_str())?.to_owned()
        }
        At::Clipboard => {
            let clipboard = sources.clipboard.as_ref()?;
            match clipboard.get("shortcutEnabled") {
                Some(Value::Bool(false)) => String::new(),
                _ => clipboard.get("shortcut")?.as_str()?.to_owned(),
            }
        }
    };
    let key = found.trim();
    if key.is_empty() {
        return (!row.usual.contains(&"")).then(String::new);
    }
    if key.len() > LONGEST {
        return None;
    }
    let same = same_key(key)?;
    let usual = row.usual.iter().any(|usual| same_key(usual).as_ref() == Some(&same));
    (!usual).then(|| key.to_owned())
}

pub(crate) fn unquoted(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix('"') {
        return serde_json::from_str(&format!("\"{}\"", &rest[..rest.find('"')?])).ok();
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        return Some(rest[..rest.find('\'')?].to_owned());
    }
    let plain = raw.split(" #").next().unwrap_or_default().trim();
    (!plain.is_empty() && plain != "~" && plain != "null").then(|| plain.to_owned())
}

fn configured(list: &str, plugin: &str, key: &str) -> Option<String> {
    let mut mine = false;
    let mut inside = false;
    for line in list.lines() {
        let line = line.trim_end();
        if let Some(item) = line.strip_prefix("- ") {
            mine = item.trim().strip_prefix("id:").and_then(unquoted).as_deref() == Some(plugin);
            inside = false;
        } else if mine && line.starts_with("    ") && inside {
            if let Some((name, value)) = line.trim_start().split_once(':')
                && name == key
            {
                return unquoted(value);
            }
        } else if mine {
            inside = line.trim() == "config:";
        }
    }
    None
}

fn text_of(path: &Path) -> io::Result<Option<String>> {
    Ok(files::read(path)?.map(|bytes| String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_owned()))
}

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|error| {
        log::warn!("an old list of shortcuts is damaged: line {}", error.line());
        Value::Null
    })
}

fn clipboard(home: &Path) -> io::Result<Value> {
    let database = home.join(DATABASE);
    if !database.try_exists()? {
        let history = text_of(&home.join(HISTORY))?;
        return Ok(history.and_then(|text| parsed(&text).get_mut("settings").map(Value::take)).unwrap_or_default());
    }
    let copy = Scratch::copy_of(&database).map_err(|error| io::Error::other(error.to_string()))?;
    let settings = Connection::open(copy.database()).and_then(|db| {
        db.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |row| row.get::<_, String>(0))
    });
    match settings {
        Ok(text) => Ok(parsed(&text)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(_) => Err(io::Error::other("the old clipboard database")),
    }
}

fn read(install: &Install) -> io::Result<Option<Sources>> {
    let Some(home) = install.home() else { return Ok(None) };
    let found = legacy::stored(install, &[TRANSLATION.to_owned(), SCREENSHOT.to_owned(), SETTINGS.to_owned()]);
    if !found.complete {
        return Err(io::Error::other("the old page storage"));
    }
    let stored = found.values.into_iter().map(|(key, text)| (key, parsed(&text))).collect();
    let folder = home.join(PLUGINS);
    Ok(Some(Sources {
        stored,
        config: text_of(&folder.join(LIST))?.unwrap_or_default(),
        overrides: text_of(&folder.join(OVERRIDES))?.map_or(Value::Null, |text| parsed(&text)),
        clipboard: clipboard(&home)
            .inspect_err(|error| log::warn!("the old clipboard shortcut was not read: {}", error.kind()))
            .ok(),
    }))
}

pub fn bring(kernel: &Kernel, install: &Install) -> Result<usize, String> {
    if TABLE.iter().all(|row| kernel.key_brought(row.plugin, row.command)) {
        return Ok(0);
    }
    match read(install) {
        Ok(Some(sources)) => kernel.bring_keys(&chosen(&sources)),
        Ok(None) => Ok(0),
        Err(error) => Err(format!("the old shortcuts were not read: {}", error.kind())),
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PageKeys {
    pub next: Option<String>,
    pub previous: Option<String>,
    pub digits: Option<String>,
}

fn other_than(value: &Value, usual: &str) -> Option<String> {
    let value = value.as_str()?.trim();
    let same = same_key(value).map_or_else(|| value.eq_ignore_ascii_case(usual), |same| same_key(usual) == Some(same));
    (!value.is_empty() && value.len() <= LONGEST && !same).then(|| value.to_owned())
}

pub fn page_keys(install: &Install) -> io::Result<Option<PageKeys>> {
    if install.home().is_none() {
        return Ok(None);
    }
    let found = legacy::stored(install, &[SETTINGS.to_owned()]);
    if !found.complete {
        return Err(io::Error::other("the old settings"));
    }
    let old = found.values.get(SETTINGS).map_or(Value::Null, |text| parsed(text));
    Ok(Some(PageKeys {
        next: other_than(&old["pageNextShortcut"], "Ctrl+Tab"),
        previous: other_than(&old["pagePreviousShortcut"], "Ctrl+Shift+Tab"),
        digits: other_than(&old["pageDigitModifiers"], "Alt"),
    }))
}
