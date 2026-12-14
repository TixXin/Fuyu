use std::{
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

use serde_json::Value;

use super::super::{antigravity, claude_code, claude_desktop, codex_usage, cursor, dsh, sessions, workbuddy};

const ANTIGRAVITY_DATA_DIRS: [&str; 3] = ["antigravity", "antigravity-ide", "antigravity-cli"];
const CODEX_SCAN_DAYS: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TranscriptFormat {
    ClaudeJsonl,
    AntigravityJsonl,
    CodexJsonl,
    DshCheckpoint,
    WorkbuddyJsonl,
    CursorJsonl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LocatedTranscript {
    pub(super) path: PathBuf,
    pub(super) format: TranscriptFormat,
}

pub(super) fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && !id.trim_start().starts_with('-')
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains("..")
        && !id.contains('\0')
}

pub(super) fn locate_transcript(
    home_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
) -> Option<LocatedTranscript> {
    if !valid_session_id(session_id) {
        return None;
    }
    match provider {
        "claudeCode" => locate_claude(home_dir, session_id).map(|path| LocatedTranscript {
            path,
            format: TranscriptFormat::ClaudeJsonl,
        }),
        "antigravity" => locate_antigravity(home_dir, agent_dir, session_id).map(|path| LocatedTranscript {
            path,
            format: TranscriptFormat::AntigravityJsonl,
        }),
        "codex" => locate_codex(home_dir, session_id).map(|path| LocatedTranscript {
            path,
            format: TranscriptFormat::CodexJsonl,
        }),
        "dsh" => locate_dsh(home_dir, session_id).map(|path| LocatedTranscript {
            path,
            format: TranscriptFormat::DshCheckpoint,
        }),
        "workbuddy" => locate_workbuddy(home_dir, session_id).map(|path| LocatedTranscript {
            path,
            format: TranscriptFormat::WorkbuddyJsonl,
        }),
        "cursor" => locate_cursor(home_dir, session_id).map(|path| LocatedTranscript {
            path,
            format: TranscriptFormat::CursorJsonl,
        }),
        _ => None,
    }
}

fn locate_claude(home_dir: &Path, session_id: &str) -> Option<PathBuf> {
    let projects = claude_code::config_dir(home_dir).join("projects");
    if let Some(found) = find_in_project_dirs(&projects, session_id) {
        return Some(found);
    }
    if session_id.starts_with("local_") {
        let desktop = claude_desktop::sessions(home_dir, 0);
        if let Some(entry) = desktop.values().find(|item| item.local_id.as_deref() == Some(session_id)) {
            return find_in_project_dirs(&projects, &entry.cli_session_id);
        }
    }
    None
}

fn find_in_project_dirs(projects: &Path, session_id: &str) -> Option<PathBuf> {
    let target = format!("{session_id}.jsonl");
    let entries = fs::read_dir(projects).ok()?;
    for project in entries.flatten() {
        let candidate = project.path().join(&target);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn locate_antigravity(home_dir: &Path, agent_dir: &Path, session_id: &str) -> Option<PathBuf> {
    let saved_dir = agent_dir.join("agent-antigravity");
    for entry in fs::read_dir(saved_dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
            continue;
        };
        if value["conversationId"].as_str() != Some(session_id) {
            continue;
        }
        if let Some(transcript_path) = value["transcriptPath"].as_str().map(PathBuf::from) {
            if let Some(found) = pick_antigravity_file(&transcript_path) {
                return Some(found);
            }
        }
        if let Some(brain_dir) = value["artifactDirectoryPath"].as_str().map(PathBuf::from) {
            let logs = brain_dir.join(".system_generated").join("logs");
            if let Some(found) = pick_antigravity_logs(&logs) {
                return Some(found);
            }
        }
    }
    let gemini = antigravity::gemini_dir(home_dir);
    for dir in ANTIGRAVITY_DATA_DIRS {
        let logs = gemini
            .join(dir)
            .join("brain")
            .join(session_id)
            .join(".system_generated")
            .join("logs");
        if let Some(found) = pick_antigravity_logs(&logs) {
            return Some(found);
        }
    }
    None
}

fn pick_antigravity_file(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let full = path.with_file_name("transcript_full.jsonl");
    if full.is_file() {
        return Some(full);
    }
    let compact = path.with_file_name("transcript.jsonl");
    compact.is_file().then_some(compact)
}

fn pick_antigravity_logs(logs: &Path) -> Option<PathBuf> {
    let full = logs.join("transcript_full.jsonl");
    if full.is_file() {
        return Some(full);
    }
    let compact = logs.join("transcript.jsonl");
    compact.is_file().then_some(compact)
}

fn locate_codex(home_dir: &Path, session_id: &str) -> Option<PathBuf> {
    let sessions_root = codex_usage::codex_home(home_dir).join("sessions");
    let mut days = Vec::new();
    for year in read_subpaths(&sessions_root) {
        for month in read_subpaths(&year) {
            days.extend(read_subpaths(&month));
        }
    }
    days.sort();
    let mut candidates = Vec::new();
    for day in days.iter().rev().take(CODEX_SCAN_DAYS) {
        for path in read_subpaths(day) {
            if path.extension().is_none_or(|ext| ext != "jsonl") || !path.is_file() {
                continue;
            }
            if path.file_name().is_some_and(|name| name.to_string_lossy().contains(session_id)) {
                return Some(path);
            }
            candidates.push(path);
        }
    }
    for path in candidates {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let mut first = String::new();
        if BufReader::new(file).read_line(&mut first).is_ok() {
            if let Some((id, _)) = sessions::parse_codex_meta(&first) {
                if id == session_id {
                    return Some(path);
                }
            }
        }
    }
    None
}

fn locate_dsh(home_dir: &Path, session_id: &str) -> Option<PathBuf> {
    let file_name = format!("{session_id}.json");
    for root in dsh::homes(home_dir) {
        let candidate = root
            .join("storages")
            .join("session_projcache")
            .join("sessions")
            .join(&file_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn locate_workbuddy(home_dir: &Path, session_id: &str) -> Option<PathBuf> {
    for dir in workbuddy::data_dirs(home_dir) {
        if let Some(found) = find_in_project_dirs(&dir.join("projects"), session_id) {
            return Some(found);
        }
    }
    None
}

fn locate_cursor(home_dir: &Path, session_id: &str) -> Option<PathBuf> {
    let projects = cursor::home(home_dir).join("projects");
    let file_name = format!("{session_id}.jsonl");
    for project in read_subpaths(&projects) {
        let candidate = project.join("agent-transcripts").join(session_id).join(&file_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn read_subpaths(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default()
}
