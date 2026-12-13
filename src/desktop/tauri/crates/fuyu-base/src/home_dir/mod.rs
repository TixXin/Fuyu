pub mod lock;

use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub const ENV: &str = "FUYU_HOME";
pub const POINTER_FILE: &str = "home.json";
pub const PORTABLE_MARKER: &str = "fuyu-portable.txt";
const PORTABLE_DIR: &str = "data";
const DEFAULT_DIR: &str = ".fuyu";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Env,
    Portable,
    Pointer,
    Default,
    AppData,
}

static HOME: OnceLock<(PathBuf, Source)> = OnceLock::new();
static PORTABLE_BLOCKED: OnceLock<PathBuf> = OnceLock::new();

pub fn set_home(home: PathBuf, source: Source) -> Result<(), (PathBuf, Source)> {
    HOME.set((home, source))
}

pub fn set_portable_blocked(path: PathBuf) -> Result<(), PathBuf> {
    PORTABLE_BLOCKED.set(path)
}

pub fn current() -> Option<&'static Path> {
    HOME.get().map(|(home, _)| home.as_path())
}

pub fn source() -> Source {
    HOME.get().map_or(Source::AppData, |(_, source)| *source)
}

pub fn allows_auto_hooks(source: Source) -> bool {
    source != Source::Env
}

#[derive(Deserialize)]
struct Pointer {
    home: String,
}

pub fn pointed_home(text: &str) -> Option<PathBuf> {
    let pointer: Pointer = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let home = PathBuf::from(pointer.home.trim());
    home.is_absolute().then_some(home)
}

pub fn resolve(env: Option<&str>, portable: Option<&Path>, pointer: Option<&str>, profile: Option<&Path>, app_data: &Path) -> (PathBuf, Source) {
    if let Some(home) = env.map(str::trim).filter(|value| !value.is_empty()).map(PathBuf::from).filter(|home| home.is_absolute()) {
        return (home, Source::Env);
    }
    if let Some(home) = portable.filter(|home| home.is_absolute()) {
        return (home.to_path_buf(), Source::Portable);
    }
    if let Some(home) = pointer.and_then(pointed_home) {
        return (home, Source::Pointer);
    }
    match profile {
        Some(profile) => (profile.join(DEFAULT_DIR), Source::Default),
        None => (app_data.to_path_buf(), Source::AppData),
    }
}

pub fn portable_marked(exe_dir: &Path) -> Option<PathBuf> {
    exe_dir.join(PORTABLE_MARKER).is_file().then(|| exe_dir.join(PORTABLE_DIR))
}

pub fn writable(dir: &Path) -> bool {
    let probe = dir.join(".fuyu-write-test");
    let ok = std::fs::create_dir_all(dir).is_ok() && std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

#[derive(Debug, PartialEq, Eq)]
pub enum Portable {
    Off,
    Ready(PathBuf),
    Blocked(PathBuf),
}

pub fn portable_in(exe_dir: Option<&Path>) -> Portable {
    match exe_dir.and_then(portable_marked) {
        None => Portable::Off,
        Some(home) if writable(&home) => Portable::Ready(home),
        Some(home) => Portable::Blocked(home),
    }
}

pub fn portable_blocked() -> Option<&'static Path> {
    PORTABLE_BLOCKED.get().map(PathBuf::as_path)
}

pub fn profile() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub fn default_home() -> Option<PathBuf> {
    profile().map(|profile| profile.join(DEFAULT_DIR))
}

#[cfg(not(target_os = "macos"))]
pub fn app_data_dir(identifier: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|roaming| PathBuf::from(roaming).join(identifier))
}

#[cfg(target_os = "macos")]
pub fn app_data_dir(identifier: &str) -> Option<PathBuf> {
    profile().map(|profile| profile.join("Library").join("Application Support").join(identifier))
}

pub fn real_home_for(identifier: &str) -> Option<PathBuf> {
    let app_data = app_data_dir(identifier)?;
    let env = std::env::var(ENV).ok();
    let pointer = std::fs::read_to_string(app_data.join(POINTER_FILE)).ok();
    Some(resolve(env.as_deref(), None, pointer.as_deref(), profile().as_deref(), &app_data).0)
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::pointed_home;
    use super::{portable_in, portable_marked, resolve, Portable, Source, PORTABLE_MARKER};
    use std::{fs, path::Path};

    const APP_DATA: &str = r"C:\Users\me\AppData\Roaming\com.tixxin.fuyu";
    #[cfg(windows)]
    const PROFILE: &str = r"C:\Users\me";

    #[cfg(windows)]
    fn home(env: Option<&str>, pointer: Option<&str>) -> (String, Source) {
        let (home, source) = resolve(env, None, pointer, Some(Path::new(PROFILE)), Path::new(APP_DATA));
        (home.display().to_string(), source)
    }

    #[cfg(windows)]
    #[test]
    fn the_default_home_is_dot_fuyu_in_the_profile() {
        assert_eq!(home(None, None), (r"C:\Users\me\.fuyu".into(), Source::Default));
    }

    #[cfg(windows)]
    #[test]
    fn the_environment_comes_first_then_the_pointer() {
        let pointer = r#"{ "home": "D:\\Sync\\fuyu" }"#;
        assert_eq!(home(Some(r"E:\fuyu"), Some(pointer)), (r"E:\fuyu".into(), Source::Env));
        assert_eq!(home(None, Some(pointer)), (r"D:\Sync\fuyu".into(), Source::Pointer));
        assert_eq!(home(Some("  "), Some(pointer)).1, Source::Pointer);
    }

    #[cfg(windows)]
    #[test]
    fn relative_or_broken_paths_are_ignored() {
        assert_eq!(home(Some("fuyu"), None).1, Source::Default);
        assert_eq!(pointed_home(r#"{ "home": "relative" }"#), None);
        assert_eq!(pointed_home("not json"), None);
        assert_eq!(pointed_home("\u{feff}{ \"home\": \"D:\\\\x\" }").map(|path| path.display().to_string()), Some(r"D:\x".into()));
    }

    #[test]
    fn without_a_profile_the_app_data_folder_stays() {
        let (home, source) = resolve(None, None, None, None, Path::new(APP_DATA));
        assert_eq!((home.display().to_string(), source), (APP_DATA.into(), Source::AppData));
    }

    #[test]
    fn the_portable_folder_comes_after_the_environment_and_before_the_pointer() {
        let root = std::env::temp_dir();
        let env = root.join("env-home");
        let portable = root.join("portable").join("data");
        let pointed = root.join("pointed");
        let pointer = serde_json::json!({ "home": pointed.display().to_string() }).to_string();
        let profile = root.join("me");
        let pick = |env: Option<&Path>, portable: Option<&Path>| {
            let env = env.map(|path| path.display().to_string());
            resolve(env.as_deref(), portable, Some(&pointer), Some(&profile), Path::new(APP_DATA))
        };
        assert_eq!(pick(Some(&env), Some(&portable)), (env.clone(), Source::Env));
        assert_eq!(pick(None, Some(&portable)), (portable.clone(), Source::Portable));
        assert_eq!(pick(None, Some(Path::new("data"))), (pointed.clone(), Source::Pointer));
        assert_eq!(pick(None, None), (pointed, Source::Pointer));
        assert_eq!(resolve(None, Some(&portable), None, Some(&profile), Path::new(APP_DATA)), (portable, Source::Portable));
    }

    #[test]
    fn only_a_marker_next_to_the_exe_turns_on_portable_mode() {
        let root = std::env::temp_dir().join(format!("fuyu-portable-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        assert_eq!(portable_marked(&root), None);
        assert_eq!(portable_in(Some(&root)), Portable::Off);
        assert_eq!(portable_in(None), Portable::Off);
        fs::write(root.join(PORTABLE_MARKER), "").unwrap();
        assert_eq!(portable_marked(&root), Some(root.join("data")));
        assert_eq!(portable_in(Some(&root)), Portable::Ready(root.join("data")));
        assert!(root.join("data").is_dir());
        assert!(!root.join("data").join(".fuyu-write-test").exists());
        fs::remove_dir_all(root.join("data")).unwrap();
        fs::write(root.join("data"), "a file, not a folder").unwrap();
        assert_eq!(portable_in(Some(&root)), Portable::Blocked(root.join("data")));
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn on_macos_the_app_data_folder_is_tauris_application_support_folder() {
        let dir = super::app_data_dir("com.tixxin.fuyu").expect("HOME is set");
        assert!(dir.ends_with("Library/Application Support/com.tixxin.fuyu"));
        assert_eq!(super::default_home().expect("HOME is set").file_name().and_then(|name| name.to_str()), Some(".fuyu"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn on_macos_the_lock_names_this_computer() {
        assert!(!super::lock::this_computer().is_empty());
    }
}
