use std::{fs, path::Path, time::UNIX_EPOCH};

use chrono::DateTime;
use serde::{Deserialize, Serialize};

use super::{diagnostics::CRASH_LOG_FILES, frontend_log};

pub const FILE_NAME: &str = "version-start.json";
const LINE_TIME: &str = "%Y-%m-%d %H:%M:%S%:z";
const LINE_TIME_STEP_MS: u64 = 1_000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionStart {
    version: String,
    first_start_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCrash {
    pub at_ms: u64,
    pub log: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct LastRecord<'a> {
    version: Option<&'a str>,
    at_ms: Option<u64>,
}

pub fn mark_start(home: &Path, version: &str) {
    if let Ok(now) = u64::try_from(chrono::Utc::now().timestamp_millis()) {
        mark_start_at(home, version, now);
    }
}

fn mark_start_at(home: &Path, version: &str, now_ms: u64) {
    if first_start(home, version).is_some_and(|start| start <= now_ms) {
        return;
    }
    let start = VersionStart { version: version.to_string(), first_start_at_ms: now_ms };
    let Ok(text) = serde_json::to_string(&start) else { return };
    let _ = fs::create_dir_all(home);
    let _ = fuyu_base::fs_write::replace_file(&home.join(FILE_NAME), text.as_bytes());
}

fn first_start(home: &Path, version: &str) -> Option<u64> {
    let text = fs::read_to_string(home.join(FILE_NAME)).ok()?;
    let start: VersionStart = serde_json::from_str(&text).ok()?;
    (start.version == version).then_some(start.first_start_at_ms)
}

pub fn new_crash(home: &Path, version: &str) -> Option<NewCrash> {
    let started = first_start(home, version);
    CRASH_LOG_FILES
        .iter()
        .filter_map(|name| {
            let path = home.join(name);
            let at_ms = new_record_at(&path, *name == frontend_log::FILE_NAME, version, started)?;
            Some(NewCrash { at_ms, log: path.display().to_string() })
        })
        .max_by_key(|crash| crash.at_ms)
}

fn new_record_at(path: &Path, skip_non_errors: bool, version: &str, started: Option<u64>) -> Option<u64> {
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let record = last_record(&text, skip_non_errors)?;
    match (record.version, record.at_ms) {
        (Some(written_by), _) if written_by != version => None,
        (Some(_), Some(at)) => started.is_none_or(|start| at + LINE_TIME_STEP_MS > start).then_some(at),
        _ => modified_ms(path).filter(|at| started.is_some_and(|start| *at >= start)),
    }
}

fn modified_ms(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    u64::try_from(modified.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

fn last_record(text: &str, skip_non_errors: bool) -> Option<LastRecord<'_>> {
    let mut lines = text
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty() && !(skip_non_errors && frontend_log::is_non_error_line(line)))
        .peekable();
    lines.peek()?;
    Some(lines.find(|line| !line.starts_with(char::is_whitespace)).map(parse_line).unwrap_or_default())
}

fn parse_line(line: &str) -> LastRecord<'_> {
    let mut words = line.split_whitespace();
    let (Some(date), Some(time)) = (words.next(), words.next()) else {
        return LastRecord::default();
    };
    let at_ms = DateTime::parse_from_str(&format!("{date} {time}"), LINE_TIME)
        .ok()
        .and_then(|at| u64::try_from(at.timestamp_millis()).ok());
    let version = at_ms.and_then(|_| words.next()?.strip_prefix('v'));
    LastRecord { version, at_ms }
}

#[cfg(test)]
#[path = "crash_notice_tests.rs"]
mod tests;
