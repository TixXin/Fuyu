use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use app_kernel::{Kernel, Preferences};
use app_migrate::{island, island::Island, legacy, old::Install, settings, shortcuts, shortcuts::PageKeys, switches, switches::Switches, wings};
use app_shell_core::{
    pages::shortcut::{digit_modifiers, normalize},
    settings::{IslandSettings, LookSettings},
    wing::WingSettings,
};
use app_shell_settings::Proxy;
use app_system_machine::secrets::{RELEASE_SPACE, Secrets};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

#[cfg(target_os = "macos")]
use crate::tastes::MAC;
use crate::{
    proxy::{NAME, OWNER},
    tastes::{ISLAND, LANGUAGE, LOOK, PROXY, WINGS},
};

const OLD: &str = "FUYU_NEXT_OLD";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BOARD: &str = "fuyu-custom-panels";
pub(crate) const SWITCHES: &str = "legacy_plugin_switches";
const PAGE_KEYS: &str = "island_keys_brought";
const ISLAND_SETTINGS: &str = "island_settings_brought";
const WINGS_BROUGHT: &str = "wings_brought";
const PROXY_FILE: &str = "network-proxy.json";
const PROXY_SAFE: &str = "network-proxy";
const PROXY_BROUGHT: &str = "proxy_brought";
const RELEASED: bool = option_env!("FUYU_RELEASE_NAME").is_some();

fn beneath(profile: &OsStr, name: &str) -> Option<OsString> {
    let profile = Path::new(profile);
    let folder = match name {
        "USERPROFILE" | "HOME" => profile.to_path_buf(),
        "APPDATA" => profile.join("AppData").join("Roaming"),
        "LOCALAPPDATA" => profile.join("AppData").join("Local"),
        _ => return None,
    };
    Some(folder.into_os_string())
}

fn install(released: bool, read: impl Fn(&str) -> Option<OsString>, program: Option<&Path>) -> Install {
    if released {
        return Install::here(read, program, VERSION);
    }
    let profile = read(OLD);
    Install::here(|name| beneath(profile.as_deref()?, name), None, VERSION)
}

pub fn kept(home: &Path, key: &str) -> Option<String> {
    match settings::read(home) {
        Ok(settings::State::Loaded(document)) => document.keys().remove(key),
        Ok(_) => None,
        Err(error) => {
            log::warn!("the settings of the old version were not read: {error}");
            None
        }
    }
}

pub fn current() -> Install {
    let program = std::env::current_exe().ok();
    install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent))
}

pub fn home() -> Option<PathBuf> {
    current().home()
}

fn saved_switches(file: &Path) -> Option<Switches> {
    let parts: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    serde_json::from_value(parts.get(SWITCHES)?.clone()).ok()
}

pub fn switches() -> Option<Switches> {
    let program = std::env::current_exe().ok();
    let places = crate::places::Places::locate(|name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
    if let Ok(located) = places && let Some(saved) = saved_switches(&located.places.settings()) {
        return Some(saved);
    }
    switches::read(&current()).unwrap_or_else(|error| {
        log::warn!("which parts of the old version were on was not read: {}", error.kind());
        None
    })
}

fn keep_switches(kept: &Preferences, install: &Install) -> Result<(), String> {
    if kept.get::<Switches>(SWITCHES)?.is_some() {
        return Ok(());
    }
    let found = switches::snapshot(install).map_err(|error| error.to_string())?;
    if found.retry {
        return Err("incomplete legacy switches".into());
    }
    if let Some(old) = found.switches {
        kept.edit(|parts| {
            if !parts.contains_key(SWITCHES) {
                put(parts, SWITCHES, &old)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

pub fn board() -> Option<String> {
    let install = current();
    install.home().and_then(|home| kept(&home, BOARD))
        .or_else(|| legacy::host_settings(&install, &[BOARD]).ok()??.remove(BOARD))
}

fn old_keys(secrets: Option<&Secrets>) -> Option<legacy::Keys> {
    secrets
        .filter(|_| RELEASED)
        .map(|new| legacy::Keys::system(new.clone(), RELEASE_SPACE))
}

pub fn proxy(kept: &Preferences, secrets: Option<&Secrets>) -> Proxy {
    let program = std::env::current_exe().ok();
    let install = install(
        RELEASED,
        |name| std::env::var_os(name),
        program.as_deref().and_then(Path::parent),
    );
    if let Some(home) = install.home()
        && let Err(error) = bring_proxy(kept, &home, old_keys(secrets).as_ref(), RELEASED)
    {
        log::warn!("the proxy of the old version was not brought over: {error}");
    }
    let (proxy, trouble) = kept.read(PROXY);
    if let Some(trouble) = trouble {
        log::warn!("the proxy is not understood, so the one of the system is used: {trouble}");
    }
    proxy
}

fn bring_proxy(
    kept: &Preferences,
    home: &Path,
    keys: Option<&legacy::Keys>,
    with_password: bool,
) -> Result<(), String> {
    if matches!(kept.get::<bool>(PROXY_BROUGHT), Ok(Some(true))) {
        return Ok(());
    }
    let old: Proxy = match std::fs::read_to_string(home.join(PROXY_FILE)) {
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| "its file is damaged")?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.kind().to_string()),
    };
    let mine = kept.get::<Proxy>(PROXY)?;
    if mine.as_ref().is_none_or(|mine| *mine == old) {
        let password = if with_password && !old.username.is_empty() {
            bring_password(keys)
        } else {
            Ok(())
        };
        if mine.is_none() && old != Proxy::default() {
            kept.set(PROXY, &old)?;
        }
        password?;
    }
    kept.set(PROXY_BROUGHT, &true)
}

fn bring_password(keys: Option<&legacy::Keys>) -> Result<(), String> {
    let keys = keys.ok_or("the password store is not available")?;
    let told = |error: app_system_base::Error| error.message;
    if keys
        .new
        .list(OWNER, None)
        .map_err(told)?
        .iter()
        .any(|name| name == NAME)
    {
        return Ok(());
    }
    match keys
        .old
        .read(&format!("{}{PROXY_SAFE}", keys.space), NAME)
        .map_err(told)?
    {
        Some(password) if !password.is_empty() => {
            keys.new.set(OWNER, NAME, &password).map_err(told)
        }
        _ => Ok(()),
    }
}

pub fn serve(kernel: &Kernel, secrets: Option<&Secrets>) -> Result<(), String> {
    let program = std::env::current_exe().ok();
    let keys = old_keys(secrets);
    let install = install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
    bring_shortcuts(kernel, &install);
    legacy::provide(kernel, install, keys)
}

fn bring_shortcuts(kernel: &Kernel, install: &Install) {
    match shortcuts::bring(kernel, install) {
        Ok(0) => {}
        Ok(moved) => log::info!("{moved} shortcuts came over from the old version"),
        Err(error) => log::warn!("{error}"),
    }
}

fn with_page_keys(current: &IslandSettings, old: &PageKeys) -> IslandSettings {
    let usual = IslandSettings::default();
    let mut next = current.clone();
    let key = |chosen: &Option<String>| chosen.as_deref().and_then(normalize);
    if current.next == usual.next {
        next.next = key(&old.next).unwrap_or(next.next);
    }
    if current.previous == usual.previous {
        next.previous = key(&old.previous).unwrap_or(next.previous);
    }
    if current.digits == usual.digits
        && let Some(digits) = &old.digits
    {
        next.digits = digit_modifiers(digits);
    }
    next
}

pub(super) fn part<T: DeserializeOwned>(parts: &Map<String, Value>, key: &str) -> Result<Option<T>, String> {
    parts.get(key).cloned().map(serde_json::from_value).transpose().map_err(|error| format!("{key}: {error}"))
}

pub(super) fn put(parts: &mut Map<String, Value>, key: &str, value: &impl Serialize) -> Result<(), String> {
    parts.insert(key.to_owned(), serde_json::to_value(value).map_err(|error| error.to_string())?);
    Ok(())
}

fn keep_page_keys(kept: &Preferences, old: &PageKeys) -> Result<bool, String> {
    kept.edit(|parts| {
        if parts.get(PAGE_KEYS) == Some(&Value::Bool(true)) {
            return Ok(false);
        }
        let current: IslandSettings = part(parts, ISLAND)?.unwrap_or_default();
        let next = with_page_keys(&current, old);
        if next != current {
            put(parts, ISLAND, &next)?;
        }
        put(parts, PAGE_KEYS, &true)?;
        Ok(next != current)
    })
}

fn same_value(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => left.as_f64() == right.as_f64(),
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(a, b)| same_value(a, b))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| right.get(key).is_some_and(|other| same_value(value, other)))
        }
        _ => left == right,
    }
}

fn merge(current: &mut Value, usual: &Value, old: &Map<String, Value>) {
    let Some(target) = current.as_object_mut() else { return };
    for (key, value) in old {
        match (key.as_str(), value) {
            ("motion" | "tuck" | "scenes" | "layout" | "peek", Value::Object(inner)) if !inner.is_empty() => {
                let Some(usual_inner) = usual.get(key) else { continue };
                let mut child = match target.get(key) {
                    Some(Value::Object(existing)) => Value::Object(existing.clone()),
                    None | Some(Value::Null) => Value::Object(Map::new()),
                    Some(_) => continue,
                };
                merge(&mut child, usual_inner, inner);
                if child.as_object().is_some_and(|map| !map.is_empty()) || target.contains_key(key) {
                    target.insert(key.clone(), child);
                }
            }
            ("collapse_by_page" | "page_sizes" | "names" | "docks", Value::Object(inner)) if !inner.is_empty() => {
                let mut child = match target.get(key) {
                    Some(Value::Object(existing)) => existing.clone(),
                    None | Some(Value::Null) => Map::new(),
                    Some(_) => continue,
                };
                for (page, value) in inner {
                    child.entry(page.clone()).or_insert_with(|| value.clone());
                }
                if !child.is_empty() || target.contains_key(key) {
                    target.insert(key.clone(), Value::Object(child));
                }
            }
            _ => {
                let Some(default) = usual.get(key) else { continue };
                let matches_usual = target.get(key).is_none_or(|now| same_value(now, default));
                if matches_usual && !(target.get(key).is_none() && same_value(value, default)) {
                    target.insert(key.clone(), value.clone());
                }
            }
        }
    }
}

fn fill<T: Default + PartialEq + Serialize + DeserializeOwned>(parts: &mut Map<String, Value>, key: &str, old: &Map<String, Value>) -> Result<(), String> {
    if old.is_empty() {
        return Ok(());
    }
    let current: T = part(parts, key)?.unwrap_or_default();
    let unreadable = |error: serde_json::Error| error.to_string();
    let usual = serde_json::to_value(T::default()).map_err(unreadable)?;
    let mut next = match parts.get(key) {
        Some(Value::Object(raw)) => Value::Object(raw.clone()),
        None | Some(Value::Null) => Value::Object(Map::new()),
        Some(_) => return Err(format!("{key}: expected an object")),
    };
    let before = next.clone();
    merge(&mut next, &usual, old);
    if next == before {
        return Ok(());
    }
    let validated: T = serde_json::from_value(next.clone()).map_err(unreadable)?;
    if validated != current || parts.get(key).is_some_and(|raw| !same_value(raw, &next)) {
        parts.insert(key.to_owned(), next);
    }
    Ok(())
}

fn keep_language(parts: &mut Map<String, Value>, old: Option<&str>) -> Result<(), String> {
    if let Some(chosen) = old && !parts.contains_key(LANGUAGE) {
        put(parts, LANGUAGE, &chosen)?;
    }
    Ok(())
}

fn keep_island(kept: &Preferences, old: &Island) -> Result<(), String> {
    kept.edit(|parts| {
        if parts.get(ISLAND_SETTINGS) == Some(&Value::Bool(true)) {
            return Ok(());
        }
        keep_language(parts, old.language)?;
        fill::<IslandSettings>(parts, ISLAND, &old.island)?;
        fill::<LookSettings>(parts, LOOK, &old.look)?;
        #[cfg(target_os = "macos")]
        fill::<app_shell_settings::MacSettings>(parts, MAC, &old.mac)?;
        put(parts, ISLAND_SETTINGS, &true)
    })
}

fn once<T>(
    kept: &Preferences,
    mark: &'static str,
    read: impl FnOnce() -> io::Result<Option<T>>,
    keep: impl FnOnce(&Preferences, &T) -> Result<(), String>,
) -> Option<&'static str> {
    if matches!(kept.get::<bool>(mark), Ok(Some(true))) {
        return None;
    }
    let done = match read() {
        Ok(Some(old)) => keep(kept, &old),
        Ok(None) => return None,
        Err(error) => Err(error.to_string()),
    };
    done.err().map(|error| {
        log::warn!("will retry old settings: {mark}: {error}");
        mark
    })
}

fn bring_from(kept: &Preferences, install: &Install) -> Vec<&'static str> {
    let pages = once(kept, PAGE_KEYS, || shortcuts::page_keys(install), |kept, old| keep_page_keys(kept, old).map(drop));
    let island = once(kept, ISLAND_SETTINGS, || island::read(install), keep_island);
    let wings = once(kept, WINGS_BROUGHT, || wings::read(install), |kept, old| {
        kept.edit(|parts| {
            if parts.get(WINGS_BROUGHT) == Some(&Value::Bool(true)) {
                return Ok(());
            }
            fill::<WingSettings>(parts, WINGS, old)?;
            put(parts, WINGS_BROUGHT, &true)
        })
    });
    [pages, island, wings].into_iter().flatten().collect()
}

pub fn before_display(file: PathBuf, install: &Install) {
    let (kept, trouble) = Preferences::open(file);
    if trouble.is_some() || !matches!(kept.get::<bool>(ISLAND_SETTINGS), Ok(None | Some(false))) {
        return;
    }
    if kept.get::<String>(LANGUAGE).is_ok_and(|lang| lang.is_none())
        && let Ok(Some(language)) = island::read_language(install)
        && let Err(error) = kept.edit(|parts| keep_language(parts, Some(language)))
    {
        log::warn!("the old language could not be kept: {error}");
    }
}

pub fn bring_island(kept: Preferences, lang: crate::words::Lang, tell: impl FnOnce(String)) {
    let install = current();
    let mut failed = bring_from(&kept, &install);
    if let Err(error) = keep_switches(&kept, &install) {
        log::warn!("will retry old plugin switches: {error}");
        failed.push(SWITCHES);
    }
    if failed.is_empty() {
        return;
    }
    let zh = lang == crate::words::Lang::Zh;
    let names: Vec<_> = failed.iter().map(|mark| match (*mark, zh) {
        (PAGE_KEYS, true) => "翻页键",
        (PAGE_KEYS, false) => "page shortcuts",
        (WINGS_BROUGHT, true) => "侧边翼",
        (WINGS_BROUGHT, false) => "side wings",
        (SWITCHES, true) => "插件开关",
        (SWITCHES, false) => "plugin switches",
        (_, true) => "岛屿设置",
        (_, false) => "island settings",
    }).collect();
    tell(if zh {
        format!("旧版{}没搬完，下次启动会重试", names.join("、"))
    } else {
        format!("Will retry importing {} at next start", names.join(", "))
    });
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod delayed {
    use super::*;

    #[test]
    fn a_repaired_list_survives_removing_the_source_and_new_settings_win() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("new/settings.json");
        let list = folder.path().join("plugins-v3/plugins.yml");
        let install = Install { asked: Some(folder.path().to_string_lossy().into_owned()), ..Install::default() };
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        let kept = Preferences::open(data.clone()).0;
        std::fs::write(&list, "- id: timer\n  disabled: bad\n- id: ask").unwrap();
        assert!(keep_switches(&kept, &install).is_err());
        assert!(saved_switches(&data).is_none());
        std::fs::write(&list, "- id: timer\n  disabled: true\n- id: ask").unwrap();
        keep_switches(&kept, &install).unwrap();
        std::fs::write(&list, "- id: timer").unwrap();
        keep_switches(&kept, &install).unwrap();
        std::fs::remove_file(list).unwrap();
        let saved = saved_switches(&data).unwrap();
        assert!(saved.plugins().any(|(id, on)| id.ends_with("/timer") && !on));
        assert!(saved.plugins().any(|(id, on)| id.ends_with("/ask") && on));
        assert!(saved.restoration().any(|(id, on)| id.ends_with("/timer") && !on));
        assert!(!saved.restoration().any(|(id, _)| id.ends_with("/stock")));
    }
}
