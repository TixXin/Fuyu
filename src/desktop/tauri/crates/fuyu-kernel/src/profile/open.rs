use std::{
    ffi::{OsStr, OsString},
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use fuyu_base::user_error::UserError;
use serde::Serialize;
use serde_json::Value;

use super::{cli, format};

pub const PROFILE_OPEN_EVENT: &str = "profile-open-requested";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileOpen {
    File(PathBuf),
    Url(String),
    Install(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingProfile {
    pub source: &'static str,
    pub label: String,
    pub profile: Value,
}

static PENDING: Mutex<Option<ProfileOpen>> = Mutex::new(None);

pub fn find_in_args<I, S>(args: I, cwd: Option<&Path>) -> Option<ProfileOpen>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<OsString> = args.into_iter().map(|arg| arg.as_ref().to_os_string()).collect();
    match cli::parse(&args, cwd)? {
        Ok(cli::Command::Hand(request)) => Some(request),
        _ => None,
    }
}

pub fn store_pending(request: ProfileOpen) {
    *PENDING.lock().unwrap_or_else(PoisonError::into_inner) = Some(request);
}

pub fn take_pending() -> Option<ProfileOpen> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner).take()
}

pub fn read_file(path: &Path) -> Result<String, UserError> {
    let read_error = |error: std::io::Error| UserError::new("file.read", format!("Could not read {}.", path.display())).arg("path", path.display().to_string()).detail(error);
    let file = std::fs::File::open(path).map_err(read_error)?;
    let mut bytes = Vec::new();
    file.take(format::MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(read_error)?;
    if bytes.len() > format::MAX_BYTES {
        return Err(UserError::new("profile.tooLarge", "The profile is larger than 1 MB."));
    }
    String::from_utf8(bytes).map_err(|_| UserError::new("profile.notJson", "The profile is not valid JSON."))
}
