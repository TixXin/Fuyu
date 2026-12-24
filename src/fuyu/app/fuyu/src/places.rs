use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

pub const NAME: &str = "com.tixxin.fuyu-next.dev";
pub const HOME: &str = "FUYU_NEXT_HOME";
const PLUGINS: &str = "FUYU_NEXT_PLUGINS";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub data: PathBuf,
    pub plugins: Option<PathBuf>,
}

impl Places {
    pub fn find(read: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let folder = |name: &str| read(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let usual = || {
            if cfg!(windows) {
                folder("APPDATA")
            } else {
                folder("HOME").map(|home| home.join("Library").join("Application Support"))
            }
        };
        folder(HOME).or_else(|| usual().map(|usual| usual.join(NAME))).map(|data| Self { data, plugins: folder(PLUGINS) })
    }

    pub fn log(&self) -> PathBuf {
        self.data.join("logs").join("fuyu.log")
    }

    pub fn crashes(&self) -> PathBuf {
        self.data.join("crashes.json")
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

fn stamp(path: &Path) -> u64 {
    path.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = if cfg!(windows) { "C:\\here" } else { "/here" };

    #[test]
    fn a_folder_of_your_own_must_be_absolute() {
        let find = |home: &str| Places::find(|name| match name {
            HOME => Some(home.into()),
            "APPDATA" | "HOME" => Some(HERE.into()),
            _ => None,
        });
        assert_eq!(find(HERE).map(|places| places.data), Some(PathBuf::from(HERE)));
        assert!(find("here").is_some_and(|places| places.data.starts_with(HERE) && places.data.ends_with(NAME)));
        assert_eq!(Places::find(|_| None), None);
    }

    #[test]
    fn two_folders_have_two_doors() {
        let door = |data: &str| Places { data: data.into(), plugins: None }.door();
        assert_eq!(door("C:\\A"), door("c:\\a"));
        assert_ne!(door("C:\\A"), door("C:\\B"));
    }
}
