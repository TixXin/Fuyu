use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use serde_json::Value;

use super::markers::{CLAUDE_CODE_NOTIFICATION_FILE_NAME, CODEX_NOTIFICATION_FILE_NAME};
use super::snapshot::{current_unix_millis, system_time_to_unix_millis};

const WAITING_TYPES: [&str; 6] = [
    "permission_prompt",
    "elicitation_dialog",
    "agent_needs_input",
    "ask_user_question",
    "document_review",
    "browser_interaction",
];
const REMEMBERED_SESSIONS: usize = 16;
const TRANSCRIPT_WRITE_SLACK_MS: i64 = 2000;

pub type WaitingNotifications = HashMap<String, i64>;

static NOTIFICATIONS: Mutex<NotificationLog> = Mutex::new(NotificationLog::new());

pub fn waiting_session_id(input: &str) -> Option<String> {
    let input = serde_json::from_str::<Value>(input.trim_start_matches('\u{feff}').trim()).ok()?;
    let asks_permission = input["hook_event_name"] == "PermissionRequest";
    let waiting_notification = input["notification_type"]
        .as_str()
        .is_some_and(|kind| WAITING_TYPES.contains(&kind));
    if !asks_permission && !waiting_notification {
        return None;
    }
    input["session_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

pub fn is_waiting(
    notifications: &WaitingNotifications,
    session_id: &str,
    updated_at: i64,
) -> bool {
    notifications
        .get(session_id)
        .is_some_and(|notified_at| *notified_at + TRANSCRIPT_WRITE_SLACK_MS >= updated_at)
}

#[derive(Debug, Default)]
pub struct Notified {
    pub waiting: WaitingNotifications,
    pub compacting: HashMap<String, i64>,
    pub saved_waiting: WaitingNotifications,
}

pub fn notified(app_dir: &Path, now: i64) -> Notified {
    let (mut waiting, mut compacting): (WaitingNotifications, HashMap<String, i64>) = {
        let mut log = NOTIFICATIONS.lock().unwrap_or_else(PoisonError::into_inner);
        log.refresh_all(app_dir);
        let waiting = log.sessions.iter().cloned().collect();
        let compacting = log.compacting.iter().filter(|(_, started_at)| now - started_at < COMPACTION_LIMIT_MS).cloned().collect();
        (waiting, compacting)
    };
    let saved = saved_notifications(&app_dir.join(NOTIFICATIONS_DIR), now, super::may_change_hook_files());
    for (session_id, notified_at) in &saved.waiting {
        let known = waiting.entry(session_id.clone()).or_insert(*notified_at);
        *known = (*known).max(*notified_at);
    }
    compacting.retain(|session_id, _| !saved.sessions.contains(session_id));
    compacting.extend(saved.compacting);
    Notified { waiting, compacting, saved_waiting: saved.waiting }
}

pub fn waiting_notifications(app_dir: &Path) -> WaitingNotifications {
    let mut waiting: WaitingNotifications = {
        let mut log = NOTIFICATIONS.lock().unwrap_or_else(PoisonError::into_inner);
        log.refresh_all(app_dir);
        log.sessions.iter().cloned().collect()
    };
    let saved = saved_notifications(&app_dir.join(NOTIFICATIONS_DIR), current_unix_millis(), super::may_change_hook_files());
    for (session_id, notified_at) in saved.waiting {
        let known = waiting.entry(session_id).or_insert(notified_at);
        *known = (*known).max(notified_at);
    }
    waiting
}

pub const NOTIFICATIONS_DIR: &str = "agent-notifications";
const NOTIFICATION_MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
const HELD_PREFIX: &str = "dsh-";

fn held_until_settled(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with(HELD_PREFIX))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Waiting,
    CompactionStarted,
    CompactionEnded,
    Other,
}

fn event_of(input: &str) -> Option<(String, Event)> {
    if let Some((session_id, starts)) = compaction_event(input) {
        return Some((session_id, if starts { Event::CompactionStarted } else { Event::CompactionEnded }));
    }
    if let Some(session_id) = waiting_session_id(input) {
        return Some((session_id, Event::Waiting));
    }
    let input = serde_json::from_str::<Value>(input.trim_start_matches('\u{feff}').trim()).ok()?;
    let session_id = input["session_id"].as_str().filter(|id| !id.is_empty())?;
    Some((session_id.to_string(), Event::Other))
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SavedNotifications {
    pub waiting: WaitingNotifications,
    pub compacting: HashMap<String, i64>,
    pub sessions: HashSet<String>,
}

pub fn saved_notifications(dir: &Path, now: i64, prune: bool) -> SavedNotifications {
    saved_notifications_in(&[dir], now, prune)
}

pub fn saved_notifications_in(dirs: &[&Path], now: i64, prune: bool) -> SavedNotifications {
    let drop = |path: &Path| {
        if prune {
            fs::remove_file(path).ok();
        }
    };
    let mut newest: HashMap<String, (i64, PathBuf, Event)> = HashMap::new();
    for entry in dirs.iter().flat_map(|dir| fs::read_dir(dir).into_iter().flatten().flatten()) {
        let path = entry.path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let modified = entry.metadata().ok().and_then(|meta| meta.modified().ok());
        let Some(saved_at) = modified.and_then(system_time_to_unix_millis) else {
            continue;
        };
        if now - saved_at > NOTIFICATION_MAX_AGE_MS {
            drop(&path);
            continue;
        }
        let Some((session_id, event)) = fs::read_to_string(&path).ok().and_then(|input| event_of(&from_source(&path, input))) else {
            continue;
        };
        let saved_at = if event == Event::Waiting && held_until_settled(&path) { now.max(saved_at) } else { saved_at };
        match newest.get(&session_id) {
            Some((known_at, _, _)) if *known_at > saved_at => drop(&path),
            _ => {
                if let Some((_, older, _)) = newest.insert(session_id, (saved_at, path, event)) {
                    drop(&older);
                }
            }
        }
    }
    let mut saved = SavedNotifications::default();
    for (session_id, (saved_at, _, event)) in newest {
        saved.sessions.insert(session_id.clone());
        match event {
            Event::Waiting => {
                saved.waiting.insert(session_id, saved_at);
            }
            Event::CompactionStarted if now - saved_at < COMPACTION_LIMIT_MS => {
                saved.compacting.insert(session_id, saved_at);
            }
            _ => {}
        }
    }
    saved
}

fn from_source(path: &Path, input: String) -> String {
    let source = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.split('-').next());
    let Some(source) = source.filter(|source| super::compat_reply(source).is_some()) else {
        return input;
    };
    let Ok(mut value) = serde_json::from_str::<Value>(input.trim_start_matches('\u{feff}').trim()) else {
        return input;
    };
    super::compat_input(source, &mut value);
    value.to_string()
}

const COMPACTION_LIMIT_MS: i64 = 10 * 60 * 1000;

pub fn compaction_event(input: &str) -> Option<(String, bool)> {
    let input = serde_json::from_str::<Value>(input.trim_start_matches('\u{feff}').trim()).ok()?;
    let starts = match input["hook_event_name"].as_str()? {
        "PreCompact" => true,
        "PostCompact" => false,
        _ => return None,
    };
    let session_id = input["session_id"].as_str().filter(|id| !id.is_empty())?;
    Some((session_id.to_string(), starts))
}

pub fn compacting_sessions(app_dir: &Path, now: i64) -> HashMap<String, i64> {
    let mut compacting: HashMap<String, i64> = {
        let mut log = NOTIFICATIONS.lock().unwrap_or_else(PoisonError::into_inner);
        log.refresh_all(app_dir);
        log.compacting
            .iter()
            .filter(|(_, started_at)| now - started_at < COMPACTION_LIMIT_MS)
            .cloned()
            .collect()
    };
    let saved = saved_notifications(&app_dir.join(NOTIFICATIONS_DIR), now, super::may_change_hook_files());
    compacting.retain(|session_id, _| !saved.sessions.contains(session_id));
    compacting.extend(saved.compacting);
    compacting
}

struct NotificationLog {
    stamps: Vec<(PathBuf, (u64, Option<SystemTime>))>,
    sessions: Vec<(String, i64)>,
    compacting: Vec<(String, i64)>,
}

impl NotificationLog {
    const fn new() -> Self {
        Self {
            stamps: Vec::new(),
            sessions: Vec::new(),
            compacting: Vec::new(),
        }
    }

    fn refresh_all(&mut self, app_dir: &Path) {
        self.refresh(&app_dir.join(CLAUDE_CODE_NOTIFICATION_FILE_NAME));
        self.refresh(&app_dir.join(CODEX_NOTIFICATION_FILE_NAME));
    }

    fn refresh(&mut self, path: &Path) {
        let Ok(metadata) = fs::metadata(path) else {
            return;
        };
        let stamp = (metadata.len(), metadata.modified().ok());
        match self.stamps.iter_mut().find(|(known, _)| known == path) {
            Some((_, known)) if *known == stamp => return,
            Some((_, known)) => *known = stamp,
            None => self.stamps.push((path.to_path_buf(), stamp)),
        }
        let Some(notified_at) = stamp.1.and_then(system_time_to_unix_millis) else {
            return;
        };
        let Ok(bytes) = fs::read(path) else {
            return;
        };
        let input = String::from_utf8_lossy(&bytes);
        if let Some((session_id, starts)) = compaction_event(&input) {
            self.compacting.retain(|(known, _)| *known != session_id);
            if starts {
                if self.compacting.len() >= REMEMBERED_SESSIONS {
                    self.compacting.remove(0);
                }
                self.compacting.push((session_id, notified_at));
            }
        } else if let Some(session_id) = waiting_session_id(&input) {
            self.remember(session_id, notified_at);
        }
    }

    fn remember(&mut self, session_id: String, notified_at: i64) {
        self.sessions.retain(|(known, _)| *known != session_id);
        if self.sessions.len() >= REMEMBERED_SESSIONS {
            self.sessions.remove(0);
        }
        self.sessions.push((session_id, notified_at));
    }
}

#[cfg(test)]
mod held_tests {
    use super::*;

    #[test]
    fn a_dsh_note_stays_waiting_until_its_writer_removes_it() {
        let dir = std::env::temp_dir().join(format!("fuyu-held-notes-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("dsh-question-call-1-1.json"), r#"{"hook_event_name":"Notification","notification_type":"ask_user_question","session_id":"d1"}"#).unwrap();
        fs::write(dir.join("dsh-approval-7.json"), r#"{"hook_event_name":"PermissionRequest","session_id":"d2"}"#).unwrap();
        fs::write(dir.join("claudeCode-1.json"), r#"{"hook_event_name":"PermissionRequest","session_id":"c1"}"#).unwrap();
        let later = current_unix_millis() + 60_000;

        let waiting = saved_notifications(&dir, later, false).waiting;
        assert!(is_waiting(&waiting, "d1", later - 1_000));
        assert!(is_waiting(&waiting, "d2", later - 1_000));
        assert!(!is_waiting(&waiting, "c1", later - 1_000));

        fs::remove_file(dir.join("dsh-question-call-1-1.json")).unwrap();
        assert!(!saved_notifications(&dir, later, false).waiting.contains_key("d1"));
        assert!(saved_notifications(&dir, later + NOTIFICATION_MAX_AGE_MS, true).waiting.is_empty());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn one_pass_gives_the_same_answer_as_the_separate_reads() {
        let app = std::env::temp_dir().join(format!("fuyu-notified-{}", std::process::id()));
        let dir = app.join(NOTIFICATIONS_DIR);
        fs::remove_dir_all(&app).ok();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("claudeCode-1.json"), r#"{"hook_event_name":"PermissionRequest","session_id":"w1"}"#).unwrap();
        fs::write(dir.join("claudeCode-2.json"), r#"{"hook_event_name":"PreCompact","session_id":"k1"}"#).unwrap();
        let now = current_unix_millis();

        let one = notified(&app, now);
        assert_eq!(one.waiting, waiting_notifications(&app));
        assert_eq!(one.compacting, compacting_sessions(&app, now));
        assert_eq!(one.saved_waiting, saved_notifications(&dir, now, false).waiting);
        assert!(one.compacting.contains_key("k1"));
        fs::remove_dir_all(&app).ok();
    }
}
