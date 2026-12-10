use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "local-api.json";
const IDENTIFIER: &str = "com.tixxin.fuyu";
const HOME_ENV: &str = "FUYU_HOME";
const PORTABLE_MARKER: &str = "fuyu-portable.txt";
const PORTABLE_DIR: &str = "data";
const DEFAULT_DIR: &str = ".fuyu";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalApi {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub allow_write: bool,
    #[serde(default)]
    pub allow_notify: bool,
    pub port: u16,
    pub token: String,
}

#[derive(Debug, Default)]
pub struct Places {
    pub explicit: Option<PathBuf>,
    pub env_home: Option<String>,
    pub exe_dir: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub profile: Option<PathBuf>,
}

impl Places {
    pub fn from_system(explicit: Option<PathBuf>) -> Self {
        let profile = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        Self {
            explicit,
            env_home: std::env::var(HOME_ENV).ok(),
            exe_dir: std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)),
            app_data: app_data_dir(profile.as_deref()),
            profile,
        }
    }
}

#[cfg(windows)]
fn app_data_dir(_profile: Option<&Path>) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|roaming| PathBuf::from(roaming).join(IDENTIFIER))
}

#[cfg(target_os = "macos")]
fn app_data_dir(profile: Option<&Path>) -> Option<PathBuf> {
    profile.map(|profile| profile.join("Library").join("Application Support").join(IDENTIFIER))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn app_data_dir(profile: Option<&Path>) -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| profile.map(|profile| profile.join(".config")))
        .map(|config| config.join(IDENTIFIER))
}

fn portable_home(exe_dir: &Path) -> Option<PathBuf> {
    [Some(exe_dir), exe_dir.parent()]
        .into_iter()
        .flatten()
        .find(|dir| dir.join(PORTABLE_MARKER).is_file())
        .map(|dir| dir.join(PORTABLE_DIR))
}

pub fn locate(places: &Places) -> PathBuf {
    if let Some(path) = &places.explicit {
        return path.clone();
    }
    if let Some(home) = places.env_home.as_deref().map(str::trim).filter(|home| !home.is_empty()).map(PathBuf::from).filter(|home| home.is_absolute()) {
        return home.join(FILE_NAME);
    }
    let candidates: Vec<PathBuf> = [
        places.exe_dir.as_deref().and_then(portable_home),
        places.app_data.clone(),
        places.profile.as_ref().map(|profile| profile.join(DEFAULT_DIR)),
    ]
    .into_iter()
    .flatten()
    .map(|dir| dir.join(FILE_NAME))
    .collect();
    candidates
        .iter()
        .find(|path| path.is_file())
        .or_else(|| candidates.iter().find(|path| path.parent().is_some_and(|dir| !dir.ends_with(DEFAULT_DIR))))
        .cloned()
        .unwrap_or_else(|| PathBuf::from(FILE_NAME))
}

pub fn parse(text: &str) -> Result<LocalApi, String> {
    let config: LocalApi = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| format!("it is not valid: {error}"))?;
    if config.port == 0 || config.token.trim().is_empty() {
        return Err("it has no port or access token yet".to_string());
    }
    Ok(config)
}

pub fn load(path: &Path) -> Result<LocalApi, String> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            format!("Fuyu's local API settings were not found at {}. Open Fuyu, go to Settings > Local API and switch it on.", path.display())
        } else {
            format!("Could not read {}: {error}", path.display())
        }
    })?;
    parse(&text).map_err(|reason| format!("{} could not be used ({reason}). Open Fuyu, go to Settings > Local API and switch it on.", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fuyu-cli-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn explicit_and_env_win() {
        let places = Places { explicit: Some(PathBuf::from("/x/local-api.json")), env_home: Some("/home/me/fuyu".into()), ..Places::default() };
        assert_eq!(locate(&places), PathBuf::from("/x/local-api.json"));
        let home = std::env::temp_dir();
        let places = Places { env_home: Some(home.display().to_string()), ..Places::default() };
        assert_eq!(locate(&places), home.join(FILE_NAME));
        let places = Places { env_home: Some("relative".into()), app_data: Some(PathBuf::from("/data")), ..Places::default() };
        assert_eq!(locate(&places), PathBuf::from("/data").join(FILE_NAME));
    }

    #[test]
    fn picks_the_first_existing_file() {
        let root = temp_dir("existing");
        let app_data = root.join("app");
        let profile = root.join("profile");
        std::fs::create_dir_all(profile.join(DEFAULT_DIR)).unwrap();
        std::fs::write(profile.join(DEFAULT_DIR).join(FILE_NAME), "{}").unwrap();
        let places = Places { app_data: Some(app_data.clone()), profile: Some(profile.clone()), ..Places::default() };
        assert_eq!(locate(&places), profile.join(DEFAULT_DIR).join(FILE_NAME));
        std::fs::create_dir_all(&app_data).unwrap();
        std::fs::write(app_data.join(FILE_NAME), "{}").unwrap();
        assert_eq!(locate(&places), app_data.join(FILE_NAME));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_everywhere_points_at_app_data() {
        let places = Places { app_data: Some(PathBuf::from("/nowhere/app")), profile: Some(PathBuf::from("/nowhere/me")), ..Places::default() };
        assert_eq!(locate(&places), PathBuf::from("/nowhere/app").join(FILE_NAME));
    }

    #[test]
    fn portable_marker_next_to_the_exe_or_one_up() {
        let root = temp_dir("portable");
        let bin = root.join("bin");
        std::fs::create_dir_all(root.join(PORTABLE_DIR)).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(root.join(PORTABLE_MARKER), "").unwrap();
        std::fs::write(root.join(PORTABLE_DIR).join(FILE_NAME), "{}").unwrap();
        let places = Places { exe_dir: Some(bin), app_data: Some(root.join("app")), ..Places::default() };
        assert_eq!(locate(&places), root.join(PORTABLE_DIR).join(FILE_NAME));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parse_reads_the_island_file() {
        let config = parse("\u{feff}{ \"enabled\": true, \"allowWrite\": true, \"port\": 39271, \"token\": \"abc\" }").unwrap();
        assert_eq!(config, LocalApi { enabled: true, allow_write: true, allow_notify: false, port: 39271, token: "abc".into() });
        assert!(parse("{ \"port\": 39271, \"token\": \"\" }").is_err());
        assert!(parse("not json").is_err());
    }
}
