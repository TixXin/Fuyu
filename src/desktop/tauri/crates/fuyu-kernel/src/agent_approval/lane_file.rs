use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

const PREFIX: &str = "agent-approval.lane-";
const SUFFIX: &str = ".json";

pub fn path(home: &Path, lane: u32) -> PathBuf {
    home.join(format!("{PREFIX}{lane}{SUFFIX}"))
}

pub fn write(home: &Path, lane: u32, port: u16, token: &str) -> Result<(), String> {
    let file = path(home, lane);
    let text = json!({ "port": port, "token": token, "pid": std::process::id() }).to_string();
    fuyu_base::fs_write::replace_private_file(&file, text.as_bytes()).map_err(|error| format!("Could not write {}: {error}", file.display()))
}

pub fn remove(home: &Path, lane: u32) {
    let _ = fs::remove_file(path(home, lane));
}

pub fn prune_dead(home: &Path) -> usize {
    prune_dead_with(home, fuyu_platform::platform::process::is_alive)
}

pub fn prune_dead_with(home: &Path, is_alive: impl Fn(u32) -> bool) -> usize {
    let Ok(entries) = fs::read_dir(home) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !is_lane_file_name(name) {
            continue;
        }
        let path = entry.path();
        let Some(pid) = read_pid(&path) else {
            continue;
        };
        if pid != std::process::id() && !is_alive(pid) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

fn is_lane_file_name(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix(SUFFIX))
        .is_some_and(|lane| lane.parse::<u32>().is_ok())
}

fn read_pid(path: &Path) -> Option<u32> {
    let text = fs::read_to_string(path).ok()?;
    let parsed: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    u32::try_from(parsed.get("pid")?.as_u64()?).ok()
}
