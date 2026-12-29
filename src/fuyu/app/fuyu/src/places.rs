use std::{
    ffi::OsString,
    net::Ipv4Addr,
    path::{Path, PathBuf},
};

use app_kernel::home::{self, Search, Source};

const DEVELOPING: &str = "com.tixxin.fuyu-next.dev";
pub const NAME: &str = match option_env!("FUYU_RELEASE_NAME") {
    Some(name) => name,
    None => DEVELOPING,
};
pub const TAKES_OVER: bool = matches!(NAME.as_bytes(), b"com.tixxin.fuyu");
pub const EDITION_NEXT: bool = matches!(NAME.as_bytes(), b"com.tixxin.fuyu-next");
pub const BESIDE_THE_INSTALLED: bool = cfg!(debug_assertions) || option_env!("FUYU_RELEASE_NAME").is_none();
pub const HOME: &str = "FUYU_NEXT_HOME";
const PLUGINS: &str = "FUYU_NEXT_PLUGINS";
const LAN: &str = "FUYU_NEXT_LAN";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub data: PathBuf,
    pub plugins: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    pub places: Places,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    Unknown,
    Blocked(PathBuf),
}

fn used_by_this_version(path: &Path) -> bool {
    path.join("engine").is_dir()
        || std::fs::read_dir(path.join(app_market::backup::FOLDER)).into_iter().flatten().flatten()
            .any(|entry| entry.file_name().to_str().is_some_and(app_market::backup::is_ours_there))
}

impl Places {
    #[cfg(test)]
    pub fn find(read: impl Fn(&str) -> Option<OsString>, beside: Option<&Path>) -> Result<Self, Missing> {
        Self::locate(read, beside).map(|located| located.places)
    }

    pub fn locate(read: impl Fn(&str) -> Option<OsString>, beside: Option<&Path>) -> Result<Located, Missing> {
        let folder = |name: &str| read(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let asked = folder(HOME);
        let (data, source) = match Self::usual(&read) {
            None => (asked.ok_or(Missing::Unknown)?, Source::Asked),
            Some(usual) => {
                let asked = asked.as_ref().and_then(|path| path.to_str());
                let home = Search { asked, beside, usual: None, app_data: &usual }.find();
                if let Some(blocked) = home.blocked {
                    return Err(Missing::Blocked(blocked));
                }
                if home.source == Source::AppData
                    && let Some(previous) = home::previous(&usual).filter(|path| used_by_this_version(path))
                {
                    (previous, Source::Pointed)
                } else {
                    (home.path, home.source)
                }
            }
        };
        Ok(Located {
            places: Self { data, plugins: folder(PLUGINS) },
            source,
        })
    }

    pub fn usual(read: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
        let folder = |name: &str| read(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let above = if cfg!(windows) {
            folder("APPDATA")
        } else {
            folder("HOME").map(|home| home.join("Library").join("Application Support"))
        };
        above.map(|above| above.join(NAME))
    }

    pub fn log(&self) -> PathBuf {
        self.data.join("logs").join("fuyu.log")
    }

    pub fn crashes(&self) -> PathBuf {
        self.data.join("crashes.json")
    }

    pub fn settings(&self) -> PathBuf {
        self.engine().join("settings.json")
    }

    pub fn sounds(&self) -> PathBuf {
        self.data.join("sounds")
    }

    pub fn picture(&self) -> PathBuf {
        self.data.join("pictures").join("fuyu.png")
    }

    pub fn engine(&self) -> PathBuf {
        self.data.join("engine")
    }

    pub fn fresh_plugins(&self) -> Option<PathBuf> {
        self.plugins.clone().filter(|_| cfg!(debug_assertions))
    }

    pub fn door(&self) -> String {
        format!("{NAME}.{:016x}", stamp(&self.data))
    }
}

pub fn phones() -> Ipv4Addr {
    phones_reach(option_env!("FUYU_RELEASE_NAME").is_some(), |name| std::env::var_os(name))
}

fn phones_reach(released: bool, read: impl Fn(&str) -> Option<OsString>) -> Ipv4Addr {
    if released || read(LAN).is_some_and(|value| value == "1") { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST }
}

pub fn passwords() -> String {
    space(NAME)
}

fn space(name: &str) -> String {
    format!("{name}.")
}

fn stamp(path: &Path) -> u64 {
    path.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use app_system_machine::secrets::RELEASE_SPACE;

    use super::*;

    const HERE: &str = if cfg!(windows) { "C:\\here" } else { "/here" };

    #[test]
    fn a_trial_build_is_open_to_the_network_only_when_asked_to() {
        let asked = |value: &'static str| move |name: &str| (name == LAN).then(|| OsString::from(value));
        assert_eq!(phones_reach(true, |_| None), Ipv4Addr::UNSPECIFIED);
        assert_eq!(phones_reach(false, |_| None), Ipv4Addr::LOCALHOST);
        assert_eq!(phones_reach(false, asked("0")), Ipv4Addr::LOCALHOST);
        assert_eq!(phones_reach(false, asked("1")), Ipv4Addr::UNSPECIFIED);
    }

    #[test]
    fn a_folder_of_your_own_must_be_absolute() {
        let find = |home: &str| Places::find(|name| match name {
            HOME => Some(home.into()),
            "APPDATA" | "HOME" => Some(HERE.into()),
            _ => None,
        }, None);
        assert_eq!(find(HERE).map(|places| places.data), Ok(PathBuf::from(HERE)));
        assert!(find("here").is_ok_and(|places| places.data.starts_with(HERE) && places.data.ends_with(NAME)));
        assert_eq!(Places::find(|_| None, None), Err(Missing::Unknown));
    }

    #[test]
    fn a_marked_folder_keeps_its_data_beside_it_and_says_so_when_it_cannot() {
        let folder = tempfile::tempdir().unwrap();
        let usual = folder.path().join("appdata");
        let program = folder.path().join("program");
        std::fs::create_dir_all(&program).unwrap();
        let read = |name: &str| matches!(name, "APPDATA" | "HOME").then(|| usual.clone().into_os_string());
        let find = || Places::find(read, Some(&program)).map(|places| places.data);
        assert!(find().is_ok_and(|data| data.starts_with(&usual)));
        std::fs::write(program.join("fuyu-portable.txt"), "").unwrap();
        assert_eq!(find(), Ok(program.join("data")));
        std::fs::remove_dir_all(program.join("data")).unwrap();
        std::fs::write(program.join("data"), "a file where the folder should be").unwrap();
        assert_eq!(find(), Err(Missing::Blocked(program.join("data"))));
    }

    #[test]
    fn a_development_build_never_reaches_the_passwords_of_the_installed_one() {
        let ours = space(DEVELOPING);
        assert!(!ours.starts_with(RELEASE_SPACE) && !RELEASE_SPACE.starts_with(&ours));
        assert_eq!(space("com.tixxin.fuyu"), RELEASE_SPACE);
        assert_eq!(passwords(), space(NAME));
    }

    #[test]
    fn two_folders_have_two_doors() {
        let door = |data: &str| Places { data: data.into(), plugins: None }.door();
        assert_eq!(door("C:\\A"), door("c:\\a"));
        assert_ne!(door("C:\\A"), door("C:\\B"));
    }
}
