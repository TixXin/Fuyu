use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use app_kernel::{Kernel, Preferences};
use app_migrate::{island, island::Island, legacy, old::Install, settings, shortcuts, shortcuts::PageKeys};
use app_shell_core::{
    pages::shortcut::{digit_modifiers, normalize},
    settings::{IslandSettings, LookSettings},
};
use app_shell_settings::Proxy;
use app_system_machine::secrets::{RELEASE_SPACE, Secrets};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    proxy::{NAME, OWNER},
    tastes::{ISLAND, LANGUAGE, LOOK, PROXY},
};

const OLD: &str = "FUYU_NEXT_OLD";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BOARD: &str = "fuyu-custom-panels";
const PAGE_KEYS: &str = "island_keys_brought";
const ISLAND_SETTINGS: &str = "island_settings_brought";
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

pub fn home() -> Option<PathBuf> {
    let program = std::env::current_exe().ok();
    install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent)).home()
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
}

pub fn bring_island(kept: Preferences) {
    std::thread::spawn(move || {
        let program = std::env::current_exe().ok();
        let install = install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
        bring_from(&kept, &install);
    });
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_machine::secrets::{MemoryVault, Vault};
    use app_system_net::ProxySettings;

    use super::*;
    use app_shell_core::settings::Language;

    fn profile() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join(".fuyu")).unwrap();
        std::fs::write(folder.path().join(".fuyu").join("todos.json"), "{}").unwrap();
        folder
    }

    #[test]
    fn a_build_for_development_never_finds_the_data_of_the_installed_fuyu() {
        let mine = profile();
        let read = |name: &str| (name != OLD && name != "FUYU_HOME").then(|| mine.path().as_os_str().to_owned());
        assert!(install(false, read, Some(mine.path())).home().is_none());
        assert_eq!(install(true, read, None).home(), Some(mine.path().join(".fuyu")));
    }

    #[test]
    fn the_old_board_is_read_out_of_the_old_settings() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(kept(home.path(), BOARD), None);
        let written = r#"{"app":"fuyu","version":1,"keys":{"fuyu-custom-panels":"{}"}}"#;
        std::fs::write(home.path().join(settings::FILE), written).unwrap();
        assert_eq!(kept(home.path(), BOARD).as_deref(), Some("{}"));
    }

    struct Safe {
        vault: Arc<MemoryVault>,
        keys: legacy::Keys,
        folder: tempfile::TempDir,
    }

    const WITH_ACCOUNT: &str = r#"{"mode":"manual","scheme":"http","host":"proxy.corp","port":8080,"username":"me","bypass":"*.corp"}"#;

    fn safe(text: &str) -> (Safe, Preferences) {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join(PROXY_FILE), text).unwrap();
        let vault = Arc::new(MemoryVault::new(100, true));
        let new = Secrets::new(vault.clone(), folder.path(), "test.", Arc::new(|_| {}));
        let keys = legacy::Keys {
            old: vault.clone(),
            new,
            space: "test.".into(),
        };
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        (
            Safe {
                vault,
                keys,
                folder,
            },
            kept,
        )
    }

    #[test]
    fn the_old_proxy_comes_over_once_with_its_password() {
        let (safe, kept) = safe(WITH_ACCOUNT);
        safe.vault
            .write("test.network-proxy", "proxy", "made up")
            .unwrap();
        let bring = || bring_proxy(&kept, safe.folder.path(), Some(&safe.keys), true);
        bring().unwrap();
        let proxy: Proxy = kept.get(PROXY).unwrap().unwrap();
        let ProxySettings::Manual { url, bypass } =
            crate::proxy::route(&proxy, Some(&safe.keys.new))
        else {
            panic!()
        };
        assert_eq!(
            (url.as_str(), bypass.as_str()),
            ("http://me:made%20up@proxy.corp:8080", "*.corp")
        );
        assert_eq!(
            std::fs::read_to_string(safe.folder.path().join(PROXY_FILE)).unwrap(),
            WITH_ACCOUNT
        );
        assert_eq!(
            safe.vault
                .read("test.network-proxy", "proxy")
                .unwrap()
                .as_deref(),
            Some("made up")
        );
        safe.keys.new.remove(OWNER, NAME).unwrap();
        kept.set(PROXY, &Proxy::default()).unwrap();
        bring().unwrap();
        assert_eq!(kept.get::<Proxy>(PROXY).unwrap(), Some(Proxy::default()));
        assert!(safe.keys.new.list(OWNER, None).unwrap().is_empty());
    }

    #[test]
    fn a_proxy_chosen_here_stays_and_a_password_not_read_is_tried_again() {
        let (safe, kept) = safe(WITH_ACCOUNT);
        assert!(bring_proxy(&kept, safe.folder.path(), None, true).is_err());
        assert_eq!(
            kept.get::<Proxy>(PROXY).unwrap().unwrap().host,
            "proxy.corp"
        );
        safe.vault
            .write("test.network-proxy", "proxy", "made up")
            .unwrap();
        bring_proxy(&kept, safe.folder.path(), Some(&safe.keys), true).unwrap();
        assert_eq!(safe.keys.new.get(OWNER, None, NAME).unwrap(), "made up");

        let (safe, kept) = self::safe(WITH_ACCOUNT);
        safe.vault
            .write("test.network-proxy", "proxy", "made up")
            .unwrap();
        let mine = Proxy {
            host: "mine".into(),
            ..Proxy::default()
        };
        kept.set(PROXY, &mine).unwrap();
        bring_proxy(&kept, safe.folder.path(), Some(&safe.keys), true).unwrap();
        assert_eq!(kept.get::<Proxy>(PROXY).unwrap(), Some(mine));
        assert!(safe.keys.new.list(OWNER, None).unwrap().is_empty());

        let (safe, kept) = self::safe("{");
        assert!(bring_proxy(&kept, safe.folder.path(), Some(&safe.keys), true).is_err());
        assert_eq!(kept.get::<Proxy>(PROXY).unwrap(), None);
    }

    #[test]
    fn page_keys_fill_only_what_is_still_as_usual_and_only_when_they_make_sense() {
        let usual = IslandSettings::default();
        let old = PageKeys { next: Some("ctrl + pagedown".into()), previous: Some("Alt+Tab".into()), digits: Some("ctrl+alt".into()) };
        let got = with_page_keys(&usual, &old);
        assert_eq!((got.next.as_str(), got.previous.as_str(), got.digits.as_str()), ("Ctrl+PageDown", usual.previous.as_str(), "Ctrl+Alt"));
        let mine = IslandSettings { next: "F6".into(), digits: "Ctrl".into(), ..IslandSettings::default() };
        let got = with_page_keys(&mine, &old);
        assert_eq!((got.next.as_str(), got.digits.as_str()), ("F6", "Ctrl"));
    }

    #[test]
    fn page_keys_are_brought_once() {
        let folder = tempfile::tempdir().unwrap();
        let (kept, _) = Preferences::open(folder.path().join("settings.json"));
        let old = PageKeys { next: Some("F6".into()), ..PageKeys::default() };
        assert_eq!(keep_page_keys(&kept, &old), Ok(true));
        assert_eq!(kept.get::<IslandSettings>(ISLAND).unwrap().unwrap().next, "F6");
        assert_eq!(kept.get::<bool>(PAGE_KEYS), Ok(Some(true)));
    }

    #[test]
    fn a_whole_old_island_comes_over_once_and_leaves_what_was_chosen_here() {
        let computer = profile();
        let mut old: Value = serde_json::from_str(r##"{
            "expandTrigger": "click", "hoverExpandDelayMs": 300, "hoverCollapseDelayMs": 400, "hoverTakesKeyboard": true,
            "shelfExpandOnDrop": false, "collapseMode": "outside", "pageCollapseModes": { "todo": "manual", "music": "leave" },
            "panelWidth": 960, "maxPanelHeight": 520, "pageSizes": { "shelf": { "width": 640, "height": 400 } }, "sharePageSize": true,
            "islandCornerRadius": 32, "collapsedHeightPreset": "tall", "collapsedWidthMode": "fixed", "collapsedWidthExtra": 40,
            "collapsedFixedWidth": 600, "collapsedStripPercent": 70, "collapsedOverflowMore": false,
            "showTitle": true, "showCollapsedText": false, "collapsedTextAlign": "center", "expandStartPage": "fixed",
            "expandStartPageId": "calendar", "hoverSwitchPage": true, "hoverSwitchDelayMs": 200, "wheelSwitchPage": true,
            "panelWheelSwitchModifiers": "Ctrl", "pageArrows": false, "pageArrowKeys": false, "pageSwipe": false, "islandMonitor": "cursor",
            "islandMotion": "none", "islandBounce": "bouncy", "islandMotionSpeed": 1.5, "autoTuck": true, "autoTuckSeconds": 45,
            "autoTuckRetract": false, "autoTuckRetractDelayMs": 800, "revealOnMessage": false, "tuckedHoverAction": "expand",
            "tuckedHoverDelayMs": 250, "tuckStyle": "line", "tuckLipHeight": 6, "tuckLipWidth": 160, "maximizedAutoTuck": true,
            "tuckScenesKept": ["browser"], 
            "gameModeApps": [{ "process": "game.exe", "name": "Game", "action": "both", "onlyWhenFilled": true }],
            "notFullscreenApps": [{ "process": "video.exe", "name": "Video" }],
            "themeMode": "light", "lightBackgroundColor": "#ffffff", "lightInkColor": "#111111", "accentMode": "pick",
            "accentColor": "#ff8800", "fontFamily": "installed", "installedFontName": "Inter", "fontScale": 110
        }"##).unwrap();
        old["gameDoNotDisturb"] = cfg!(target_os = "macos").into();
        let pages = serde_json::json!({ "order": ["music", "todo"], "hidden": ["timer"], "names": { "todo": "Today" }, "placement": { "music": "left" } });
        let written = serde_json::json!({ "app": "fuyu", "version": 1, "keys": { "fuyu-settings": old.to_string(), "fuyu-island-pages": pages.to_string(), "fuyu-locale": "en" } });
        std::fs::write(computer.path().join(".fuyu").join(settings::FILE), written.to_string()).unwrap();
        let read = |name: &str| (name == OLD).then(|| computer.path().as_os_str().to_owned());
        let old_install = install(false, read, None);
        let folder = tempfile::tempdir().unwrap();
        let (kept, _) = Preferences::open(folder.path().join("settings.json"));
        let mine = IslandSettings { close_delay_ms: 900.0, ..IslandSettings::default() };
        kept.set(ISLAND, &mine).unwrap();

        bring_from(&kept, &old_install);

        let island: IslandSettings = kept.get(ISLAND).unwrap().unwrap();
        assert_eq!(island.clone().cleaned(), island, "nothing lands outside what the island allows");
        let got = serde_json::to_value(&island).unwrap();
        let usual = serde_json::to_value(IslandSettings::default()).unwrap();
        let untouched = ["bar_items", "gestures", "digits", "next", "previous"];
        let left: Vec<_> = got.as_object().unwrap().iter().filter(|(key, value)| usual[*key] == **value).map(|(key, _)| key.as_str()).filter(|key| !untouched.contains(key)).collect();
        assert_eq!(left, Vec::<&str>::new());
        assert_eq!(island.close_delay_ms, 900.0);
        assert_eq!(island.fixed_page.as_deref(), Some("@fuyu/calendar#main"));
        assert_eq!(island.layout.order, ["@fuyu/music#main", "@fuyu/todos#main"]);
        assert_eq!((island.scenes.tucks_in.len(), island.scenes.apps.len(), island.scenes.never_fullscreen.len()), (3, 1, 1));
        let look: LookSettings = kept.get(LOOK).unwrap().unwrap();
        assert_eq!((look.accent, look.base, look.ink), (Some(0xff_8800), Some(0xff_ffff), Some(0x11_1111)));
        assert_eq!((look.font.as_deref(), look.font_scale), (Some("Inter"), 1.1));
        assert_eq!(kept.get::<Language>(LANGUAGE), Ok(Some(Language::English)));

        kept.set(ISLAND, &IslandSettings::default()).unwrap();
        bring_from(&kept, &old_install);
        assert_eq!(kept.get::<IslandSettings>(ISLAND).unwrap().unwrap(), IslandSettings::default());
    }

    #[test]
    fn the_language_chosen_here_stays_and_none_is_written_for_one_never_chosen() {
        let folder = tempfile::tempdir().unwrap();
        let (kept, _) = Preferences::open(folder.path().join("settings.json"));
        keep_language(&kept, None).unwrap();
        assert_eq!(kept.get::<Language>(LANGUAGE), Ok(None));
        keep_language(&kept, Some("chinese")).unwrap();
        assert_eq!(kept.get::<Language>(LANGUAGE), Ok(Some(Language::Chinese)));
        keep_language(&kept, Some("english")).unwrap();
        assert_eq!(kept.get::<Language>(LANGUAGE), Ok(Some(Language::Chinese)));
    }

    #[test]
    fn a_folder_of_your_own_stands_in_for_the_old_data() {
        let (mine, other) = (profile(), profile());
        let read = |name: &str| Some(if name == OLD { &other } else { &mine }.path().as_os_str().to_owned());
        assert_eq!(install(false, read, None).home(), Some(other.path().join(".fuyu")));
    }
}
