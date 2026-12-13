pub mod cli;
pub mod export;
pub mod format;
pub mod open;
pub mod rules;
#[cfg(test)]
mod tests;

use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use fuyu_base::user_error::UserError;

pub use open::{find_in_args, PendingProfile, ProfileOpen};

pub const FILE_SUFFIX: &str = ".fuyu-profile";
const MAX_NAME_TRIES: u32 = 50;

pub fn write_unique(dir: &Path, stem: &str, content: &str) -> Result<PathBuf, UserError> {
    for attempt in 1..=MAX_NAME_TRIES {
        let name = if attempt == 1 { format!("{stem}{FILE_SUFFIX}") } else { format!("{stem} ({attempt}){FILE_SUFFIX}") };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(content.as_bytes())
                    .map_err(|error| UserError::new("file.write", format!("Could not write {}.", path.display())).arg("path", path.display().to_string()).detail(error))?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(UserError::new("file.create", format!("Could not create {}.", path.display())).arg("path", path.display().to_string()).detail(error));
            }
        }
    }
    Err(UserError::new("settingsBackup.tooManyNames", format!("Too many files named {stem} in {}.", dir.display())).arg("name", stem).arg("dir", dir.display().to_string()))
}

#[derive(serde::Deserialize)]
struct ParseProfileRequest {
    text: String,
}

pub fn register(
    table: &mut crate::commands::CommandTable,
    home: PathBuf,
    app_version: String,
) -> Result<(), String> {
    table.register_typed("parse_profile", |req: ParseProfileRequest, _| {
        format::parse(&req.text).map_err(crate::commands::CommandError::from)
    })?;
    table.register_typed("export_profile_json", move |_: serde_json::Value, _| {
        export::build(&home, &app_version, &export::now()).map_err(crate::commands::CommandError::from)
    })?;
    Ok(())
}
