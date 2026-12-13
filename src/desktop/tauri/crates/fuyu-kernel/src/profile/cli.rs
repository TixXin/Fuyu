use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use fuyu_base::user_error::UserError;

use super::{export, format, open::ProfileOpen};

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_BAD_INPUT: i32 = 3;
pub const EXIT_WRITE: i32 = 4;
const MAX_URL_LENGTH: usize = 2048;

pub const USAGE: &str = "Usage:
  fuyu profile export <file> [--force]   Write this computer's Fuyu profile to <file>
  fuyu profile apply <file|https-url>     Show what a profile would install and change, then apply it once you confirm
  fuyu plugins install <@scope/name>      Open the install confirmation for a market plugin

Exit codes: 0 done (apply and install: handed to Fuyu), 1 failed, 2 usage, 3 bad input, 4 could not write the file.";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Export { file: PathBuf, force: bool },
    Hand(ProfileOpen),
    Help,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub code: i32,
    pub message: String,
}

fn usage(message: impl Into<String>) -> Failure {
    Failure { code: EXIT_USAGE, message: format!("{}\n\n{USAGE}", message.into()) }
}

fn bad_input(message: impl Into<String>) -> Failure {
    Failure { code: EXIT_BAD_INPUT, message: message.into() }
}

fn text(arg: &OsStr) -> Option<&str> {
    arg.to_str()
}

pub fn is_profile_url(raw: &str) -> bool {
    raw.len() <= MAX_URL_LENGTH
        && !raw.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        && url::Url::parse(raw).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some_and(|host| !host.is_empty()) && url.username().is_empty() && url.password().is_none())
}

pub fn parse(args: &[OsString], cwd: Option<&Path>) -> Option<Result<Command, Failure>> {
    let words: Vec<Option<&str>> = args.iter().map(|arg| text(arg)).collect();
    let (Some(Some(group)), rest) = (words.first(), args.get(1..).unwrap_or_default()) else {
        return None;
    };
    let resolve = |raw: &OsStr| {
        let path = PathBuf::from(raw);
        match cwd.filter(|dir| !dir.as_os_str().is_empty()) {
            Some(base) if path.is_relative() => base.join(path),
            _ => path,
        }
    };
    let rest_text: Vec<Option<&str>> = rest.iter().map(|arg| text(arg)).collect();
    let help = |items: &[Option<&str>]| items.iter().any(|item| matches!(item, Some("--help" | "-h" | "help")));
    match *group {
        "profile" => Some(match rest_text.as_slice() {
            [] => Err(usage("Missing a profile command.")),
            items if help(items) => Ok(Command::Help),
            [Some("export"), ..] => {
                let mut file = None;
                let mut force = false;
                for (raw, word) in rest.iter().zip(&rest_text).skip(1) {
                    match word {
                        Some("--force") => force = true,
                        Some(flag) if flag.starts_with("--") => return Some(Err(usage(format!("Unknown option {flag}.")))),
                        _ if file.is_none() => file = Some(resolve(raw)),
                        _ => return Some(Err(usage("profile export takes one file."))),
                    }
                }
                file.map(|file| Command::Export { file, force }).ok_or_else(|| usage("profile export needs the file to write."))
            }
            [Some("apply"), Some(target)] if target.contains("://") => {
                if is_profile_url(target) {
                    Ok(Command::Hand(ProfileOpen::Url((*target).to_owned())))
                } else {
                    Err(bad_input(format!("{target} is not an https:// address.")))
                }
            }
            [Some("apply"), _] => Ok(Command::Hand(ProfileOpen::File(resolve(&rest[1])))),
            [Some("apply")] => Err(usage("profile apply needs a file or an https:// address.")),
            [Some("apply"), ..] => Err(usage("profile apply takes one file or address.")),
            [Some(other), ..] => Err(usage(format!("Unknown profile command {other}."))),
            [None, ..] => Err(usage("Unknown profile command.")),
        }),
        "plugins" => Some(match rest_text.as_slice() {
            items if help(items) => Ok(Command::Help),
            [Some("install"), Some(name)] => {
                if super::rules::is_plugin_id(name) {
                    Ok(Command::Hand(ProfileOpen::Install((*name).to_owned())))
                } else {
                    Err(bad_input(format!("{name} is not a plugin name like @scope/name.")))
                }
            }
            [Some("install")] => Err(usage("plugins install needs a plugin name like @fuyu/weather.")),
            _ => Err(usage("Unknown plugins command.")),
        }),
        _ => None,
    }
}

pub fn export_to(home: Option<&Path>, app_version: &str, file: &Path, force: bool) -> Result<String, Failure> {
    let home = home.ok_or_else(|| Failure { code: EXIT_FAILED, message: "Could not find Fuyu's data folder.".into() })?;
    if file.exists() && !force {
        return Err(Failure { code: EXIT_WRITE, message: format!("{} already exists. Add --force to replace it.", file.display()) });
    }
    let profile = export::build(home, app_version, &export::now()).map_err(|error| bad_input(error.to_string()))?;
    let content = format::render(&profile).map_err(|error| Failure { code: EXIT_FAILED, message: error.to_string() })?;
    std::fs::write(file, content).map_err(|error| Failure { code: EXIT_WRITE, message: format!("Could not write {}: {error}", file.display()) })?;
    let plugins = profile["plugins"].as_array().map_or(0, Vec::len);
    let settings = profile["settings"].as_object().map_or(0, serde_json::Map::len);
    Ok(format!("Wrote {} ({plugins} plugins, {settings} settings).", file.display()))
}

pub fn check_file(path: &Path) -> Result<(), UserError> {
    super::open::read_file(path).and_then(|text| format::parse(&text)).map(|_| ())
}

pub fn run(command: Command, home: Option<&Path>, app_version: &str) -> Option<Result<String, Failure>> {
    match command {
        Command::Help => Some(Ok(USAGE.to_owned())),
        Command::Export { file, force } => Some(export_to(home, app_version, &file, force)),
        Command::Hand(ProfileOpen::File(path)) => check_file(&path).err().map(|error| Err(bad_input(error.to_string()))),
        Command::Hand(_) => None,
    }
}
