use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use app_kernel::{Kernel, Preferences};
use app_migrate::{island, island::Island, legacy, old::Install, settings, shortcuts, shortcuts::PageKeys, switches, switches::Switches, wings, widgets};
use app_shell_core::{
    desktop::{old::OldDesktop, settings::Saved},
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
    tastes::{DESKTOP, ISLAND, LANGUAGE, LOOK, PROXY, WINGS},
};

const OLD: &str = "FUYU_NEXT_OLD";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BOARD: &str = "fuyu-custom-panels";
const CARDS: &str = "fuyu-desktop-widgets";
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

fn kept(home: &Path, key: &str) -> Option<String> {
    match settings::read(home) {
        Ok(settings::State::Loaded(document)) => document.keys().remove(key),
        Ok(_) => None,
        Err(error) => {
            log::warn!("the settings of the old version were not read: {error}");
            None
        }
    }
}

pub fn bring_desktop(kept: Preferences) {
    std::thread::spawn(move || {
        if let Ok(None) = kept.get::<Value>(DESKTOP) {
            let brought = self::home().and_then(|home| self::kept(&home, CARDS)).map(|text| desktop(&text));
            let saved = brought.unwrap_or_default();
            if let Err(error) = kept.set(DESKTOP, &saved) {
                log::warn!("the desktop of the old version was not kept: {error}");
            }
        }
    });
}

fn desktop(text: &str) -> Saved {
    let old = serde_json::from_str::<OldDesktop>(text).unwrap_or_default();
    let brought = old.bring(|widget, _| widgets::owner(widget).map(|(plugin, widget)| (plugin.to_owned(), widget.to_owned())));
    if !brought.left_behind.is_empty() {
        log::info!("widgets of the old desktop that are not here yet: {}", brought.left_behind.join(", "));
    }
    brought.saved
}

pub fn home() -> Option<PathBuf> {
    let program = std::env::current_exe().ok();
    install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent)).home()
}

pub fn switches() -> Option<Switches> {
    let program = std::env::current_exe().ok();
    let install = install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
    switches::read(&install).unwrap_or_else(|error| {
        log::warn!("which parts of the old version were on was not read: {}", error.kind());
        None
    })
}

pub fn board() -> Option<String> {
    kept(&home()?, BOARD)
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
    bring_shortcuts(kernel, install.clone());
    legacy::provide(kernel, install, keys)
}

fn bring_shortcuts(kernel: &Kernel, install: Install) {
    let kernel = kernel.downgrade();
    std::thread::spawn(move || {
        let Some(kernel) = kernel.upgrade() else { return };
        match shortcuts::bring(&kernel, &install) {
            Ok(0) => {}
            Ok(moved) => log::info!("{moved} shortcuts came over from the old version"),
            Err(error) => log::warn!("{error}"),
        }
    });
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

fn keep_page_keys(kept: &Preferences, old: &PageKeys) -> Result<bool, String> {
    let current: IslandSettings = kept.get(ISLAND)?.unwrap_or_default();
    let next = with_page_keys(&current, old);
    let changed = next != current;
    if changed {
        kept.set(ISLAND, &next)?;
    }
    kept.set(PAGE_KEYS, &true)?;
    Ok(changed)
}

fn merge(current: &mut Value, usual: &Value, old: &Map<String, Value>) {
    for (key, value) in old {
        match (key.as_str(), value) {
            ("motion" | "tuck" | "scenes" | "layout", Value::Object(inner)) => merge(&mut current[key], &usual[key], inner),
            ("collapse_by_page" | "page_sizes" | "names" | "docks", Value::Object(inner)) => {
                if let Some(held) = current[key].as_object_mut() {
                    for (page, value) in inner {
                        held.entry(page.clone()).or_insert_with(|| value.clone());
                    }
                }
            }
            _ if current.get(key) == usual.get(key) => current[key] = value.clone(),
            _ => {}
        }
    }
}

fn fill<T: Default + PartialEq + Serialize + DeserializeOwned>(kept: &Preferences, part: &str, old: &Map<String, Value>) -> Result<(), String> {
    if old.is_empty() {
        return Ok(());
    }
    let current: T = kept.get(part)?.unwrap_or_default();
    let unreadable = |error: serde_json::Error| error.to_string();
    let mut next = serde_json::to_value(&current).map_err(unreadable)?;
    merge(&mut next, &serde_json::to_value(T::default()).map_err(unreadable)?, old);
    let next: T = serde_json::from_value(next).map_err(unreadable)?;
    if next != current {
        kept.set(part, &next)?;
    }
    Ok(())
}

fn keep_language(kept: &Preferences, old: Option<&str>) -> Result<(), String> {
    match old {
        Some(chosen) if kept.get::<Value>(LANGUAGE)?.is_none() => kept.set(LANGUAGE, &chosen),
        _ => Ok(()),
    }
}

fn keep_island(kept: &Preferences, old: &Island) -> Result<(), String> {
    keep_language(kept, old.language)?;
    fill::<IslandSettings>(kept, ISLAND, &old.island)?;
    fill::<LookSettings>(kept, LOOK, &old.look)?;
    #[cfg(target_os = "macos")]
    fill::<app_shell_settings::MacSettings>(kept, MAC, &old.mac)?;
    kept.set(ISLAND_SETTINGS, &true)
}

fn once<T>(kept: &Preferences, mark: &str, read: io::Result<Option<T>>, keep: impl FnOnce(&Preferences, &T) -> Result<(), String>) {
    if matches!(kept.get::<bool>(mark), Ok(Some(true))) {
        return;
    }
    let done = match read {
        Ok(Some(old)) => keep(kept, &old),
        Ok(None) => return,
        Err(error) => Err(error.kind().to_string()),
    };
    if let Err(error) = done {
        log::warn!("the old island settings were not brought over: {error}");
    }
}

fn bring_from(kept: &Preferences, install: &Install) {
    once(kept, PAGE_KEYS, shortcuts::page_keys(install), |kept, old| keep_page_keys(kept, old).map(drop));
    once(kept, ISLAND_SETTINGS, island::read(install), keep_island);
    once(kept, WINGS_BROUGHT, wings::read(install), |kept, old| {
        fill::<WingSettings>(kept, WINGS, old)?;
        kept.set(WINGS_BROUGHT, &true)
    });
}

pub fn bring_island(kept: Preferences) {
    std::thread::spawn(move || {
        let program = std::env::current_exe().ok();
        let install = install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
        bring_from(&kept, &install);
    });
}

#[cfg(test)]
mod tests;
