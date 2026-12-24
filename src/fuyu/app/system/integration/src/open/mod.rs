#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

use std::path::{Path, PathBuf};

use app_system_base::{Error, Result, path::from_slash};

const MAX_TARGET: usize = 8192;
const ALWAYS_ALLOWED: [&str; 3] = ["http", "https", "mailto"];
const NEVER_ALLOWED: [&str; 7] = [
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
const RUNS_CODE_TOO: [&str; 2] = ["vbe", "wsh"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Address(String),
    File(PathBuf),
}

pub trait Launcher: Send + Sync {
    fn launch(&self, target: &Target) -> Result<()>;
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
}

pub fn parse(target: &str, declared: &[String]) -> Result<Target> {
    let target = target.trim();
    if target.is_empty() || target.len() > MAX_TARGET || target.chars().any(char::is_control) {
        return Err(Error::invalid("not something that can be opened"));
    }
    if let Some(scheme) = scheme_of(target) {
        let allowed = ALWAYS_ALLOWED.contains(&scheme.as_str())
            || declared.iter().any(|one| one.eq_ignore_ascii_case(&scheme));
        if !allowed || NEVER_ALLOWED.contains(&scheme.as_str()) {
            return Err(Error::invalid(format!(
                "{scheme}: addresses are not opened"
            )));
        }
        return Ok(Target::Address(target.to_owned()));
    }
    let path = from_slash(target);
    if is_remote(&path) {
        return Err(remote());
    }
    if !path.is_absolute() {
        return Err(Error::invalid("a file needs its absolute path"));
    }
    if !path.exists() {
        return Err(Error::not_found(format!("{target} does not exist")));
    }
    let real = path.canonicalize().ok();
    if real.as_deref().is_some_and(is_remote) {
        return Err(remote());
    }
    if runs_code(&path) || real.as_deref().is_some_and(runs_code) {
        return Err(Error::invalid("opening this would run a program"));
    }
    Ok(Target::File(path))
}

fn is_remote(path: &Path) -> bool {
    if !cfg!(windows) {
        return false;
    }
    let text = path.to_string_lossy().replace('/', "\\");
    match text.strip_prefix(r"\\?\") {
        Some(rest) => !rest.chars().nth(1).is_some_and(|colon| colon == ':'),
        None => text.starts_with(r"\\"),
    }
}

fn remote() -> Error {
    Error::invalid("network and device paths are not opened")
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
        RUNS_CODE.contains(&extension.as_str()) || RUNS_CODE_TOO.contains(&extension.as_str())
    });
    listed || marked_executable(path)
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
