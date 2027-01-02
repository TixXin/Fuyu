use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::history;
use crate::package::{self, Package};
use crate::source::Stores;

const IDENTIFIER: &str = "com.tixxin.fuyu";
const ASKED: &str = "FUYU_HOME";
const USUAL: &str = ".fuyu";
const POINTER: &str = "home.json";
const BESIDE: &str = "data";
const MOVED: &str = "home-migration.json";
const MOVING: &str = "home-copying";
const PLUGINS: &str = "plugins";

#[derive(Debug, Clone, Default)]
pub struct Install {
    pub asked: Option<String>,
    pub profile: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub web_data: Option<PathBuf>,
    pub program: Option<PathBuf>,
    pub knows_portable: bool,
    pub version: String,
}

impl Install {
    pub fn here(read: impl Fn(&str) -> Option<OsString>, program: Option<&Path>, version: &str) -> Install {
        let folder = |name: &str| read(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let profile = folder(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        let (app_data, web_data) = if cfg!(windows) {
            (
                folder("APPDATA").map(|roaming| roaming.join(IDENTIFIER)),
                folder("LOCALAPPDATA").map(|local| local.join(IDENTIFIER).join("EBWebView")),
            )
        } else {
            let library = profile.as_ref().map(|profile| profile.join("Library"));
            (
                library.as_ref().map(|library| library.join("Application Support").join(IDENTIFIER)),
                library.as_ref().map(|library| library.join("WebKit").join(IDENTIFIER)),
            )
        };
        Install {
            asked: read(ASKED).and_then(|value| value.into_string().ok()),
            profile,
            app_data,
            web_data,
            program: program.map(Path::to_path_buf),
            knows_portable: cfg!(windows),
            version: version.to_owned(),
        }
    }

    pub fn self_contained(&self) -> bool {
        self.asked().is_none() && self.portable().is_some()
    }

    pub fn stores(&self) -> std::io::Result<Stores> {
        self.web_data.as_deref().map(Stores::under).transpose().map(Option::unwrap_or_default)
    }

    pub fn home(&self) -> Option<PathBuf> {
        if self.asked().is_none()
            && let Some(folder) = self.portable()
        {
            return self.used(&folder).then_some(folder);
        }
        let asked = self.asked();
        let chosen = asked
            .clone()
            .or_else(|| self.pointed())
            .or_else(|| self.profile.as_ref().map(|profile| profile.join(USUAL)))
            .or_else(|| self.app_data.clone())?;
        if asked.is_none()
            && let Some(app_data) = self.app_data.as_ref().filter(|app_data| **app_data != chosen)
            && !chosen.join(MOVED).is_file()
            && !(self.holds(&chosen) && !chosen.join(MOVING).exists())
            && self.holds(app_data)
        {
            return Some(app_data.clone());
        }
        self.used(&chosen).then_some(chosen)
    }

    fn asked(&self) -> Option<PathBuf> {
        self.asked.as_deref().and_then(absolute)
    }

    fn portable(&self) -> Option<PathBuf> {
        if !self.knows_portable {
            return None;
        }
        let program = self.program.as_deref().filter(|folder| folder.is_absolute())?;
        let folder = program.join(BESIDE);
        (package::of(program) == Package::Portable && !folder.is_file()).then_some(folder)
    }

    fn pointed(&self) -> Option<PathBuf> {
        let text = fs::read_to_string(self.app_data.as_ref()?.join(POINTER)).ok()?;
        let pointer: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        absolute(pointer.get("home")?.as_str()?)
    }

    fn holds(&self, folder: &Path) -> bool {
        let is_app_data = self.app_data.as_deref() == Some(folder);
        let Ok(entries) = fs::read_dir(folder) else { return false };
        entries.flatten().any(|entry| {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { return false };
            if name == PLUGINS {
                return !is_app_data && entry.file_type().is_ok_and(|kind| kind.is_dir());
            }
            history::belongs(name)
        })
    }

    fn used(&self, folder: &Path) -> bool {
        folder.join(MOVED).is_file() || self.holds(folder)
    }
}

fn absolute(path: &str) -> Option<PathBuf> {
    Some(PathBuf::from(path.trim())).filter(|path| path.is_absolute())
}
