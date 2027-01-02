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

const fn snap(command: &'static str, usual: &'static [&'static str]) -> Row {
    row(At::Override(&["@fuyu/window-snap", "window-snap"], command), "@fuyu/window-snap", command, usual)
}

const TABLE: [Row; 34] = [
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
    snap("left-half", &["Ctrl+Alt+Left"]),
    snap("right-half", &["Ctrl+Alt+Right"]),
    snap("top-half", &["Ctrl+Alt+Up"]),
    snap("bottom-half", &["Ctrl+Alt+Down"]),
    snap("top-left", &["Ctrl+Alt+U"]),
    snap("top-right", &["Ctrl+Alt+I"]),
    snap("bottom-left", &["Ctrl+Alt+J"]),
    snap("bottom-right", &["Ctrl+Alt+M"]),
    snap("maximize", &["Ctrl+Alt+Enter"]),
    snap("center", &["Ctrl+Alt+C"]),
    snap("next-display", &["Ctrl+Alt+Shift+Right"]),
    snap("previous-display", &["Ctrl+Alt+Shift+Left"]),
    row(At::Stored(SETTINGS, "/islandExpandShortcut"), "fuyu", "open-island", &[""]),
    row(At::Picked("/islandLayerShortcut", "/islandLayerShortcutChosen"), "fuyu", "island-layer", &[""]),
];

#[derive(Debug, Default)]
struct Sources {
    stored: BTreeMap<String, Value>,
    config: Option<String>,
    overrides: Option<Value>,
    clipboard: Option<Value>,
}

fn chosen(sources: &Sources) -> Vec<Brought> {
    TABLE
        .iter()
        .filter(|row| match row.at {
            At::Stored(key, _) => sources.stored.contains_key(key),
            At::Picked(..) => sources.stored.contains_key(SETTINGS),
            At::Config(..) => sources.config.is_some(),
            At::Override(..) => sources.overrides.is_some(),
            At::Clipboard => sources.clipboard.is_some(),
        })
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
        At::Config(plugin, key) => configured(sources.config.as_deref()?, plugin, key)?,
        At::Override(plugins, command) => {
            plugins.iter().find_map(|plugin| sources.overrides.as_ref()?.get(plugin)?.get(command)?.as_str())?.to_owned()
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
    if raw.starts_with('"') {
        let mut stream = serde_json::Deserializer::from_str(raw).into_iter::<String>();
        let value = stream.next()?.ok()?;
        let tail = raw[stream.byte_offset()..].trim();
        return (tail.is_empty() || tail.starts_with('#')).then_some(value);
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = rest.char_indices();
        while let Some((at, ch)) = chars.next() {
            if ch == '\'' {
                if rest[at + 1..].starts_with('\'') {
                    chars.next();
                    out.push('\'');
                    continue;
                }
                let tail = rest[at + 1..].trim();
                return (tail.is_empty() || tail.starts_with('#')).then_some(out);
            }
            out.push(ch);
        }
        return None;
    }
    let plain = raw.split(" #").next().unwrap_or_default().trim();
    (!plain.is_empty() && plain != "~" && plain != "null").then(|| plain.to_owned())
}

fn configured(list: &str, plugin: &str, key: &str) -> Option<String> {
    if let Some(parsed) = crate::switches::json_array(list) {
        let items = parsed.ok()?;
        let entry = items.iter().find(|entry| entry["id"] == plugin)?;
        return entry["config"][key].as_str().map(str::to_owned);
    }
    let mut current_id = None;
    let mut found = None;
    let mut inside = false;
    let mut block = false;
    for line in list.lines().map(str::trim_end).chain(["-"]) {
        if line.is_empty() || line.trim_start().starts_with('#') || line == "---" {
            continue;
        }
        let field = if line == "-" || line.starts_with("- ") {
            if block && current_id.as_deref() == Some(plugin) && found.is_some() {
                return found;
            }
            block = true;
            current_id = None;
            found = None;
            inside = false;
            line[1..].trim_start()
        } else if block && line.starts_with("    ") {
            if inside
                && let Some((name, value)) = line.trim_start().split_once(':')
                && name == key
            {
                found = unquoted(value);
            }
            continue;
        } else if block && line.starts_with("  ") {
            inside = false;
            &line[2..]
        } else {
            continue;
        };
        if let Some(value) = field.strip_prefix("id:") {
            current_id = unquoted(value);
        } else if field == "config:" {
            inside = true;
        }
    }
    None
}

fn text_of(path: &Path) -> io::Result<Option<String>> {
    files::read(path)?.map(|bytes| {
        String::from_utf8(bytes).map(|text| text.trim_start_matches('\u{feff}').to_owned())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }).transpose()
}

fn parsed(text: &str) -> io::Result<Value> {
    serde_json::from_str::<Value>(text).ok().filter(Value::is_object)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid shortcut settings"))
}

fn config(path: &Path) -> io::Result<String> {
    let list = text_of(path)?.unwrap_or_default();
    if !crate::switches::readable(&list) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, LIST));
    }
    Ok(list)
}

fn clipboard(home: &Path) -> io::Result<Value> {
    let database = home.join(DATABASE);
    if !database.try_exists()? {
        let history = text_of(&home.join(HISTORY))?;
        if home.join("clipboard-history.db-wal").try_exists()? {
            return Err(io::Error::other("the clipboard database is missing"));
        }
        let Some(text) = history else { return Ok(Value::Null) };
        let mut old = parsed(&text)?;
        return Ok(old.get_mut("settings").map(Value::take).unwrap_or_default());
    }
    let copy = Scratch::copy_of(&database).map_err(|error| io::Error::other(error.to_string()))?;
    let settings = Connection::open(copy.database()).and_then(|db| {
        db.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |row| row.get::<_, String>(0))
    });
    match settings {
        Ok(text) => parsed(&text),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Value::Null),
        Err(_) => Err(io::Error::other("the old clipboard database")),
    }
}

fn read(install: &Install) -> Option<Sources> {
    let home = install.home()?;
    let mut stored = BTreeMap::new();
    match legacy::host_settings(install, &[TRANSLATION, SCREENSHOT, SETTINGS]) {
        Ok(Some(keys)) => {
            for key in [TRANSLATION, SCREENSHOT, SETTINGS] {
                match legacy::object(&keys, key) {
                    Ok(value) => { stored.insert(key.to_owned(), value); }
                    Err(_) => log::warn!("will retry shortcuts from {key}"),
                }
            }
        }
        Ok(None) => return None,
        Err(error) => log::warn!("will retry shortcuts from the old settings: {error}"),
    }
    let folder = home.join(PLUGINS);
    let overrides = text_of(&folder.join(OVERRIDES))
        .and_then(|text| text.map_or(Ok(Value::Null), |text| parsed(&text)));
    Some(Sources {
        stored,
        config: config(&folder.join(LIST)).inspect_err(|_| log::warn!("will retry {LIST}")).ok(),
        overrides: overrides.inspect_err(|_| log::warn!("will retry {OVERRIDES}")).ok(),
        clipboard: clipboard(&home)
            .inspect_err(|error| log::warn!("the old clipboard shortcut was not read: {}", error.kind()))
            .ok(),
    })
}

pub fn bring(kernel: &Kernel, install: &Install) -> Result<usize, String> {
    if TABLE.iter().all(|row| kernel.key_brought(row.plugin, row.command)) {
        return Ok(0);
    }
    match read(install) {
        Some(sources) => kernel.bring_keys(&chosen(&sources)),
        None => Ok(0),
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
    let Some(keys) = legacy::host_settings(install, &[SETTINGS])? else { return Ok(None) };
    let old = legacy::object(&keys, SETTINGS)?;
    Ok(Some(PageKeys {
        next: other_than(&old["pageNextShortcut"], "Ctrl+Tab"),
        previous: other_than(&old["pagePreviousShortcut"], "Ctrl+Shift+Tab"),
        digits: other_than(&old["pageDigitModifiers"], "Alt"),
    }))
}
