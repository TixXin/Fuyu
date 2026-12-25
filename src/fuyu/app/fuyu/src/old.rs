use std::{
    ffi::{OsStr, OsString},
    path::Path,
};

use app_kernel::{Kernel, Preferences};
use app_migrate::{legacy, old::Install, settings, shortcuts, shortcuts::PageKeys};
use app_shell_core::{
    pages::shortcut::{digit_modifiers, normalize},
    settings::IslandSettings,
};
use app_system_machine::secrets::{RELEASE_SPACE, Secrets};

use crate::tastes::ISLAND;

const OLD: &str = "FUYU_NEXT_OLD";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BOARD: &str = "fuyu-custom-panels";
const PAGE_KEYS: &str = "island_keys_brought";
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

pub fn board() -> Option<String> {
    let program = std::env::current_exe().ok();
    let install = install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
    kept(&install.home()?, BOARD)
}

pub fn serve(kernel: &Kernel, secrets: Option<&Secrets>) -> Result<(), String> {
    let program = std::env::current_exe().ok();
    let keys = secrets.filter(|_| RELEASED).map(|new| legacy::Keys::system(new.clone(), RELEASE_SPACE));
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

pub fn bring_page_keys(kept: Preferences) {
    std::thread::spawn(move || {
        if matches!(kept.get::<bool>(PAGE_KEYS), Ok(Some(true))) {
            return;
        }
        let program = std::env::current_exe().ok();
        let install = install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
        let done = match shortcuts::page_keys(&install) {
            Ok(Some(old)) => keep_page_keys(&kept, &old),
            Ok(None) => return,
            Err(error) => Err(error.kind().to_string()),
        };
        if let Err(error) = done {
            log::warn!("the old page keys were not brought over: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_folder_of_your_own_stands_in_for_the_old_data() {
        let (mine, other) = (profile(), profile());
        let read = |name: &str| Some(if name == OLD { &other } else { &mine }.path().as_os_str().to_owned());
        assert_eq!(install(false, read, None).home(), Some(other.path().join(".fuyu")));
    }
}
