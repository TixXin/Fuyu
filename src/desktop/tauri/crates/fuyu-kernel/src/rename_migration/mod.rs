pub mod data_dirs;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

pub const OLD_IDENTIFIER: &str = "com.focusd.island";
pub const NEW_IDENTIFIER: &str = "com.tixxin.fuyu";

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct MigrationState {
    pub from: String,
    pub copied_at: u64,
    pub credentials: bool,
    pub hooks: bool,
    pub old_install: Option<String>,
}

pub fn renamed_credential(target: &str) -> Option<String> {
    const OLD: &str = ".com.focusd.island";
    let (at, _) = target.match_indices(OLD).find(|(at, _)| {
        let rest = &target[at + OLD.len()..];
        rest.is_empty() || rest.starts_with('.')
    })?;
    Some(format!("{}.{NEW_IDENTIFIER}{}", &target[..at], &target[at + OLD.len()..]))
}
