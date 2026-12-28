use std::{fs, path::Path};

use super::panic_log::append_capped;

pub const FILE_NAME: &str = "workbuddy-credits.log";

pub fn append(home: &Path, line: &str) {
    append_capped(&home.join(FILE_NAME), line);
}

pub fn latest(home: &Path) -> Option<String> {
    let text = fs::read_to_string(home.join(FILE_NAME)).ok()?;
    text.lines().rev().map(str::trim).find(|line| !line.is_empty()).map(str::to_string)
}
