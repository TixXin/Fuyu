#[cfg(target_os = "macos")]
mod mac;
mod reveal;
#[cfg(windows)]
mod win;

use std::path::{Path, PathBuf};

use app_system_base::{
    Error, Result,
    path::{from_slash, to_slash},
};

pub use reveal::{Folder, gather};

#[cfg(target_os = "macos")]
use mac::opens_as_data;

const MAX_TARGET: usize = 8192;
const BLOCKED_SCHEMES: [&str; 7] = [
    "data",
    "file",
    "javascript",
    "ms-msdt",
    "search",
    "search-ms",
    "vbscript",
];
const RUNS_CODE: [&str; 38] = [
    "action",
    "app",
    "appimage",
    "application",
    "appref-ms",
    "applescript",
    "bat",
    "cmd",
    "com",
    "command",
    "cpl",
    "desktop",
    "exe",
    "gadget",
    "hta",
    "inf",
    "jar",
    "js",
    "jse",
    "lnk",
    "msc",
    "msi",
    "msp",
    "pif",
    "pkg",
    "ps1",
    "psm1",
    "reg",
    "scpt",
    "scr",
    "settingcontent-ms",
    "sh",
    "terminal",
    "tool",
    "url",
    "vbs",
    "workflow",
    "wsf",
];
const RUNS_CODE_TOO: [&str; 8] = [
    "fileloc", "inetloc", "mpkg", "prefpane", "scptd", "vbe", "webloc", "wsh",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Address(String),
    File(PathBuf),
}

pub trait Launcher: Send + Sync {
    fn launch(&self, target: &Target) -> Result<()>;
    fn reveal(&self, folders: &[Folder]) -> Result<()>;
}

pub struct System;

impl Launcher for System {
    fn launch(&self, target: &Target) -> Result<()> {
        #[cfg(windows)]
        return win::launch(target);
        #[cfg(target_os = "macos")]
        return mac::launch(target);
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = target;
            Err(Error::unsupported(
                "opening is not available on this system",
            ))
        }
    }

    fn reveal(&self, folders: &[Folder]) -> Result<()> {
        #[cfg(windows)]
        return win::reveal(folders);
        #[cfg(target_os = "macos")]
        return mac::reveal(folders);
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = folders;
            Err(Error::unsupported(
                "showing files is not available on this system",
            ))
        }
    }
}

pub fn parse(target: &str) -> Result<Target> {
    let target = target.trim();
    if target.is_empty() || target.len() > MAX_TARGET || target.chars().any(char::is_control) {
        return Err(Error::invalid("not something that can be opened"));
    }
    let address = scheme_of(target).filter(|_| !target.starts_with("disk:/"));
    if let Some(scheme) = address {
        if BLOCKED_SCHEMES.contains(&scheme.as_str()) {
            return Err(Error::invalid(format!(
                "{scheme}: addresses are not opened"
            )));
        }
        return Ok(Target::Address(target.to_owned()));
    }
    let path = from_slash(target);
    if !path.is_absolute() {
        return Err(Error::invalid("a file needs its absolute path"));
    }
    if !path.exists() {
        return Err(Error::not_found(format!("{target} does not exist")));
    }
    if runs_code(&path) || path.canonicalize().is_ok_and(|real| runs_code(&real)) {
        return Err(Error::invalid("opening this would run a program"));
    }
    Ok(Target::File(path))
}

pub fn name_of(target: &Target) -> String {
    match target {
        Target::File(path) => to_slash(path),
        Target::Address(address) => {
            let (scheme, rest) = address.split_once(':').unwrap_or((address, ""));
            let place = rest.strip_prefix("//").unwrap_or_default();
            let place = place
                .split(['/', '?', '#', '\\'])
                .next()
                .unwrap_or_default();
            let host = place.rsplit('@').next().unwrap_or_default();
            if host.is_empty() {
                format!("{scheme}:")
            } else {
                format!("{scheme}://{host}")
            }
        }
    }
}

fn scheme_of(target: &str) -> Option<String> {
    let (scheme, _) = target.split_once(':')?;
    let mut letters = scheme.chars();
    let valid = scheme.len() > 1
        && letters
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic())
        && letters.all(|next| next.is_ascii_alphanumeric() || matches!(next, '+' | '-' | '.'));
    valid.then(|| scheme.to_ascii_lowercase())
}

pub(crate) fn executable_extension(extension: &str) -> bool {
    RUNS_CODE.contains(&extension) || RUNS_CODE_TOO.contains(&extension)
}

fn runs_code(path: &Path) -> bool {
    let Some(name) = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
    else {
        return false;
    };
    let name = name.trim_end_matches([' ', '.']);
    if cfg!(windows) && name.contains(':') {
        return true;
    }
    let listed = name.rsplit_once('.').is_some_and(|(_, extension)| {
        let extension = extension.to_ascii_lowercase();
        executable_extension(&extension)
    });
    listed || (marked_executable(path) && !opens_as_data(path))
}

#[cfg(unix)]
fn marked_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn marked_executable(_path: &Path) -> bool {
    false
}

#[cfg(not(target_os = "macos"))]
fn opens_as_data(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_a_plugin_writes_with_disk_is_a_file_and_not_an_address() {
        let here = std::env::temp_dir();
        let written = format!("disk:{}", to_slash(&here));
        let opened = parse(&written);
        if cfg!(windows) {
            assert!(parse("disk:/tmp").is_err());
        } else {
            assert_eq!(opened.unwrap(), Target::File(here));
        }
        for address in ["https://fuyu.tix.xin", "disk:a"] {
            assert_eq!(parse(address), Ok(Target::Address(address.into())));
        }
    }
}
