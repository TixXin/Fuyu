use std::{fs, path::Path};

use super::harness;
use super::snapshot::{AgentTaskStatus, PersistedAgentStatus};
use super::third_party::is_third_party_id;

pub const DIR_NAME: &str = "agent-status-pending";

fn provider_of(file_name: &str) -> Option<&str> {
    let mut parts = file_name.strip_suffix(".json")?.rsplitn(3, '-');
    let numbers = [parts.next()?, parts.next()?];
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    numbers.into_iter().all(digits).then(|| parts.next()).flatten()
}

pub fn read(app_dir: &Path) -> Vec<(String, AgentTaskStatus)> {
    let entries = fs::read_dir(app_dir.join(DIR_NAME)).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let provider = provider_of(&name)?;
            let status = serde_json::from_str(&fs::read_to_string(entry.path()).ok()?).ok()?;
            Some((provider.to_string(), status))
        })
        .collect()
}

pub fn merged(mut persisted: PersistedAgentStatus, late: Vec<(String, AgentTaskStatus)>) -> PersistedAgentStatus {
    for (provider, status) in late {
        persisted.updated_at = persisted.updated_at.max(status.updated_at);
        if let Some((id, _)) = harness::with_status_light().find(|(id, _)| *id == provider) {
            let current = persisted.agents.entry(id).or_default();
            if status.updated_at > current.updated_at {
                *current = status;
            }
        } else if is_third_party_id(&provider) {
            let current = persisted.third_party.entry(provider).or_default();
            if status.updated_at > current.updated_at {
                current.phase = status.phase;
                current.task_id = status.task_id;
                current.updated_at = status.updated_at;
            }
        }
    }
    persisted
}

pub fn remove(app_dir: &Path, provider: &str) {
    for entry in fs::read_dir(app_dir.join(DIR_NAME)).into_iter().flatten().flatten() {
        if provider_of(&entry.file_name().to_string_lossy()) == Some(provider) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_status::{clear_agent_status_in, read_agent_status_in, AGENT_STATUS_FILE_NAME};
    use serde_json::json;

    #[test]
    fn a_status_left_for_later_shows_at_once_unless_something_newer_was_saved() {
        let dir = std::env::temp_dir().join(format!("fuyu-pending-status-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(DIR_NAME)).unwrap();
        let late = |name: &str, phase: &str, at: i64| {
            fs::write(dir.join(DIR_NAME).join(name), json!({ "phase": phase, "updatedAt": at }).to_string()).unwrap();
        };
        late("codex-20-7.json", "completed", 20);
        late("my-agent-30-8.json", "failed", 30);
        late("codex-90-7.tmp", "running", 90);
        assert_eq!(read_agent_status_in(&dir).agents["codex"].phase, "completed");

        let saved = json!({ "codex": { "phase": "running", "updatedAt": 10 }, "claudeCode": { "phase": "running", "updatedAt": 40 }, "updatedAt": 40 });
        fs::write(dir.join(AGENT_STATUS_FILE_NAME), saved.to_string()).unwrap();
        late("claudeCode-35-9.json", "completed", 35);
        let snapshot = read_agent_status_in(&dir);
        assert_eq!(snapshot.agents["codex"].phase, "completed");
        assert_eq!(snapshot.agents["claudeCode"].phase, "running");
        assert!(snapshot.others.iter().any(|agent| agent.id == "my-agent" && agent.phase == "failed"));

        assert_eq!(clear_agent_status_in(&dir, "codex").unwrap().agents["codex"].phase, "idle");
        assert_eq!(read_agent_status_in(&dir).agents["codex"].phase, "idle");
        assert!(!dir.join(DIR_NAME).join("codex-20-7.json").exists());
        assert!(dir.join(DIR_NAME).join("my-agent-30-8.json").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
