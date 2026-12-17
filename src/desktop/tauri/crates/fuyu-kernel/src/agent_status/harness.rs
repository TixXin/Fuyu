use std::path::Path;

use super::hooks_state::HookInstallState;
use super::sessions::AgentSessionSummary;
use super::notifications::{is_waiting, saved_notifications, WaitingNotifications, NOTIFICATIONS_DIR};
use super::{antigravity, claude_code, codebuddy, codex, copilot, cursor, doubao, droid, dsh, grok, hermes, kimi_code, mimo, opencode, pi, qoder, qwen, third_party, trae, workbuddy, zcode};

pub const HARNESSES: &[Harness] = &[
    codex::HARNESS,
    claude_code::HARNESS,
    workbuddy::HARNESS,
    antigravity::HARNESS,
    dsh::HARNESS,
    opencode::HARNESS,
    qoder::HARNESS,
    codebuddy::HARNESS,
    qwen::HARNESS,
    trae::HARNESS,
    trae::CN_HARNESS,
    zcode::HARNESS,
    kimi_code::HARNESS,
    mimo::HARNESS,
    grok::HARNESS,
    copilot::HARNESS,
    droid::HARNESS,
    pi::HARNESS,
    cursor::HARNESS,
    doubao::HARNESS,
    hermes::HARNESS,
];

pub struct Harness {
    pub id: &'static str,
    pub hooks: Option<Hooks>,
    pub status_light: Option<StatusLight>,
    pub sessions: Option<SessionReader>,
    pub remote: Option<RemoteFiles>,
}

pub type SessionReader = fn(&ScanRoots, i64, i64) -> Vec<AgentSessionSummary>;

pub struct ScanRoots<'a> {
    pub home_dir: &'a Path,
    pub local_app_dir: Option<&'a Path>,
}

pub struct HookEnv<'a> {
    pub home_dir: &'a Path,
    pub running_script: &'a Path,
    pub status_script: &'a Path,
}

pub struct Hooks {
    pub install: fn(&HookEnv) -> Result<(), String>,
    pub check: fn(&HookEnv) -> HookInstallState,
    pub uninstall: fn(&HookEnv) -> Result<(), String>,
}

pub struct StatusLight {
    pub running_marker: &'static str,
    pub running_hold: &'static str,
    pub saved_inputs: &'static [&'static str],
}

pub struct RemoteFiles {
    pub find: &'static [&'static str],
    pub session_dirs: &'static [&'static str],
    pub files: &'static [&'static str],
    pub checkpoint_dirs: &'static [&'static str],
}

pub fn with_status_light() -> impl Iterator<Item = (&'static str, &'static StatusLight)> {
    HARNESSES
        .iter()
        .filter_map(|harness| harness.status_light.as_ref().map(|light| (harness.id, light)))
}

pub fn with_hooks() -> impl Iterator<Item = (&'static str, &'static Hooks)> {
    HARNESSES
        .iter()
        .filter_map(|harness| harness.hooks.as_ref().map(|hooks| (harness.id, hooks)))
}

fn with_remote() -> impl Iterator<Item = (&'static str, &'static RemoteFiles)> {
    HARNESSES
        .iter()
        .filter_map(|harness| harness.remote.as_ref().map(|remote| (harness.id, remote)))
}

pub fn reports_remotely(id: &str) -> bool {
    with_remote().any(|(remote_id, _)| remote_id == id)
}

pub fn remote_ids() -> Vec<&'static str> {
    with_remote().map(|(id, _)| id).collect()
}

pub fn remote_find_lines() -> String {
    with_remote()
        .flat_map(|(_, remote)| remote.find.iter())
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn is_mirrored_file(remote: &str) -> bool {
    with_remote().any(|(_, files)| {
        files.files.contains(&remote)
            || (files.session_dirs.iter().any(|dir| remote.starts_with(dir)) && remote.ends_with(".jsonl"))
            || files.checkpoint_dirs.iter().any(|dir| {
                remote.strip_prefix(dir).is_some_and(|name| {
                    (name.ends_with(".json") || name.ends_with(".pbtxt")) && !name.contains('/')
                })
            })
    })
}

pub fn extra_sessions(roots: &ScanRoots, now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    let waiting = roots
        .local_app_dir
        .map(|app_dir| saved_notifications(&app_dir.join(NOTIFICATIONS_DIR), now, false).waiting)
        .unwrap_or_default();
    extra_sessions_with(roots, now, window_ms, &waiting)
}

pub fn extra_sessions_with(roots: &ScanRoots, now: i64, window_ms: i64, waiting: &WaitingNotifications) -> Vec<AgentSessionSummary> {
    HARNESSES
        .iter()
        .filter_map(|harness| harness.sessions)
        .flat_map(|read| read(roots, now, window_ms))
        .chain(third_party::sessions(roots, now, window_ms))
        .map(|mut summary| {
            if summary.phase == "running" && is_waiting(waiting, &summary.session_id, summary.updated_at) {
                summary.phase = "waiting";
            }
            summary
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_status::hooks_state::AgentHooksState;
    use crate::agent_status::snapshot::{agent_status_snapshot_from_persisted, PersistedAgentStatus};
    use serde_json::json;

    #[test]
    fn every_harness_is_listed_once() {
        let mut ids: Vec<_> = HARNESSES.iter().map(|harness| harness.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), HARNESSES.len());
        assert_eq!(
            with_status_light().map(|(id, _)| id).collect::<Vec<_>>(),
            ["codex", "claudeCode", "workbuddy", "antigravity", "dsh", "qoder", "codebuddy", "qwen", "trae", "traeCn", "zcode", "kimiCode", "grok", "copilot", "droid", "pi", "cursor"]
        );
        assert_eq!(
            with_hooks().map(|(id, _)| id).collect::<Vec<_>>(),
            ["codex", "claudeCode", "workbuddy", "antigravity", "dsh", "opencode", "qoder", "codebuddy", "qwen", "trae", "traeCn", "zcode", "kimiCode", "mimo", "grok", "copilot", "droid", "pi", "cursor"]
        );
        assert_eq!(remote_ids(), ["codex", "claudeCode", "antigravity", "dsh", "opencode", "pi"]);
    }

    #[test]
    fn the_status_file_keeps_its_shape() {
        let stored = json!({
            "codex": { "phase": "running", "taskId": "t-1", "updatedAt": 5 },
            "updatedAt": 9,
            "somethingElse": 1,
        });
        let persisted: PersistedAgentStatus = serde_json::from_value(stored).unwrap();
        assert_eq!(persisted.agents["codex"].phase, "running");
        assert_eq!(persisted.agents["claudeCode"].phase, "idle");
        let written = serde_json::to_value(&persisted).unwrap();
        assert_eq!(written["codex"]["taskId"], json!("t-1"));
        assert_eq!(written["claudeCode"]["phase"], json!("idle"));
        assert_eq!(written["updatedAt"], json!(9));
        assert!(serde_json::from_value::<PersistedAgentStatus>(json!({ "codex": "running" })).is_err());

        let snapshot = serde_json::to_value(agent_status_snapshot_from_persisted(persisted, "p".into())).unwrap();
        assert_eq!(snapshot["codex"]["phase"], json!("running"));
        assert_eq!(snapshot["claudeCode"]["phase"], json!("idle"));
        assert_eq!(snapshot["statusPath"], json!("p"));
    }

    #[test]
    fn hooks_state_keeps_its_shape() {
        let state = AgentHooksState {
            agents: [("codex", HookInstallState::Current), ("claudeCode", HookInstallState::NotInstalled)].into(),
            scripts_outdated: true,
        };
        assert_eq!(
            serde_json::to_value(state).unwrap(),
            json!({ "codex": "current", "claudeCode": "notInstalled", "scriptsOutdated": true })
        );
    }

    #[test]
    fn remote_files_come_from_the_list() {
        let lines = remote_find_lines();
        assert!(lines.contains("  find .claude/projects -mindepth 2"));
        assert!(lines.contains("  find .codex/sessions -mindepth 4"));
        assert!(lines.contains("echo .codex/session_index.jsonl"));
        assert!(is_mirrored_file(".claude/projects/p/a.jsonl"));
        assert!(is_mirrored_file(".codex/session_index.jsonl"));
        assert!(!is_mirrored_file(".claude/projects/p/a.json"));
        assert!(!is_mirrored_file(".workbuddy/projects/p/a.jsonl"));
        assert!(is_mirrored_file(".dsh/storages/session_projcache/sessions/s.json"));
        assert!(!is_mirrored_file(".dsh/storages/session_projcache/sessions/s.jsonl"));
        assert!(!is_mirrored_file(".dsh/storages/session_projcache/sessions/p/s.json"));
    }
}
