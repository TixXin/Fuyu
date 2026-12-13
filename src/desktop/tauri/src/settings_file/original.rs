use std::{fs, io, path::Path};

use serde_json::{Map, Value};

pub(crate) const DIR: &str = "settings-before-kernel";
const PAGE_FILE: &str = "local-storage.json";
const MAX_PAGE_BYTES: usize = 32 * 1024 * 1024;

pub(super) fn keep_file(home: &Path) -> io::Result<()> {
    let kept = home.join(DIR);
    if kept.is_dir() {
        return Ok(());
    }
    let preparing = home.join(format!("{DIR}.tmp"));
    if preparing.exists() {
        fs::remove_dir_all(&preparing)?;
    }
    fs::create_dir_all(&preparing)?;
    match fs::copy(home.join(super::FILE_NAME), preparing.join(super::FILE_NAME)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::rename(&preparing, &kept)
}

pub(super) fn keep_page(home: &Path, stored: &str) -> Result<(), String> {
    let readable = stored.len() <= MAX_PAGE_BYTES && serde_json::from_str::<Map<String, Value>>(stored).is_ok_and(|keys| keys.values().all(Value::is_string));
    if !readable {
        return Err("Not a copy of the page's settings.".into());
    }
    keep_file(home).map_err(|error| error.to_string())?;
    let page = home.join(DIR).join(PAGE_FILE);
    if page.exists() {
        return Ok(());
    }
    crate::fs_write::replace_file(&page, stored.as_bytes()).map_err(|error| error.to_string())
}
