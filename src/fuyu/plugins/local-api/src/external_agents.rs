use fuyu_contracts_agents::{Session, Status, jump::Host};
use serde::Serialize;
use serde_json::{Value, json};

use crate::notify::is_valid_source;
use crate::routes::ApiError;

pub const MAX_SOURCES: usize = 16;
pub const LOCAL_API_OWNER: &str = "local-api";
const MAX_NAME_CHARS: usize = 40;
const MAX_TITLE_CHARS: usize = 120;
const MAX_TASK_ID_CHARS: usize = 100;
const MAX_HOST_CHARS: usize = 64;
const MAX_CWD_CHARS: usize = 260;
pub const STALE_AFTER_MS: u64 = 10 * 60 * 1_000;
pub const REMOTE_AGENTS: &[&str] = &[
    "codex",
    "claudeCode",
    "antigravity",
    "dsh",
    "opencode",
    "pi",
];
pub const PHASES: &[&str] = &["idle", "running", "waiting", "completed", "failed"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalAgentStatus {
    pub id: String,
    pub name: String,
    pub phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    pub updated_at: i64,
    #[serde(skip)]
    pub source: String,
    #[serde(skip)]
    pub started_ms: u64,
    #[serde(skip)]
    pub updated_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReport {
    pub source: String,
    pub name: Option<String>,
    pub phase: String,
    pub title: Option<String>,
    pub task_id: Option<String>,
    pub host: Option<String>,
    pub agent: Option<String>,
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ExternalAgentsStore {
    entries: Vec<ExternalAgentStatus>,
}

fn optional_text(params: &Value, key: &str, max_chars: usize) -> Result<Option<String>, String> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.chars().nth(max_chars).is_some() {
                Err(format!("\"{key}\" can be at most {max_chars} characters."))
            } else {
                Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
            }
        }
        Some(_) => Err(format!("\"{key}\" must be a string.")),
    }
}

pub fn parse_report(params: &Value) -> Result<AgentReport, ApiError> {
    let source = params.get("source").and_then(Value::as_str).unwrap_or_default();
    if !is_valid_source(source) {
        return Err(ApiError::new(
            400,
            "\"source\" must be 1-32 lowercase letters, digits or '-'.",
        ));
    }
    let phase = params.get("phase").and_then(Value::as_str).unwrap_or_default();
    if !PHASES.contains(&phase) {
        return Err(ApiError::new(
            400,
            "\"phase\" must be idle, running, waiting, completed or failed.",
        ));
    }
    let agent = optional_text(params, "agent", 16).map_err(|msg| ApiError::new(400, msg))?;
    if let Some(ref kind) = agent
        && !REMOTE_AGENTS.contains(&kind.as_str())
    {
        return Err(ApiError::new(
            400,
            format!("\"agent\" must be {}.", REMOTE_AGENTS.join(" or ")),
        ));
    }
    let field = |name: &str, limit: usize| optional_text(params, name, limit).map_err(|msg| ApiError::new(400, msg));
    Ok(AgentReport {
        source: source.to_owned(),
        name: field("name", MAX_NAME_CHARS)?,
        phase: phase.to_owned(),
        title: field("title", MAX_TITLE_CHARS)?,
        task_id: field("taskId", MAX_TASK_ID_CHARS)?,
        host: field("host", MAX_HOST_CHARS)?,
        agent,
        cwd: field("cwd", MAX_CWD_CHARS)?,
    })
}

impl ExternalAgentsStore {
    pub fn report(
        &mut self,
        params: &Value,
        default_name: &str,
        now_ms: u64,
    ) -> Result<ExternalAgentStatus, ApiError> {
        let parsed = parse_report(params)?;
        let id = format!("{LOCAL_API_OWNER}/{}", parsed.source);
        let existing = self.entries.iter().position(|entry| entry.id == id);
        if existing.is_none() && self.entries.len() >= MAX_SOURCES {
            return Err(ApiError::new(
                429,
                format!("At most {MAX_SOURCES} agent sources can report at once."),
            ));
        }
        let previous = existing.map(|idx| &self.entries[idx]);
        let name = parsed
            .name
            .or_else(|| previous.map(|prev| prev.name.clone()))
            .unwrap_or_else(|| default_name.to_owned());
        let started_ms = previous.map_or(now_ms, |prev| prev.started_ms);
        let status = ExternalAgentStatus {
            id,
            name,
            phase: parsed.phase,
            task_id: parsed.task_id,
            title: parsed.title.or_else(|| previous.and_then(|prev| prev.title.clone())),
            host: parsed.host.or_else(|| previous.and_then(|prev| prev.host.clone())),
            agent: parsed.agent.or_else(|| previous.and_then(|prev| prev.agent.clone())),
            cwd: parsed.cwd.or_else(|| previous.and_then(|prev| prev.cwd.clone())),
            updated_at: i64::try_from(now_ms).unwrap_or(i64::MAX),
            source: parsed.source,
            started_ms,
            updated_ms: now_ms,
        };
        match existing {
            Some(idx) => self.entries[idx] = status.clone(),
            None => self.entries.push(status.clone()),
        }
        Ok(status)
    }

    pub fn clear_source(&mut self, params: &Value) -> Result<Value, ApiError> {
        let source = match params.get("source") {
            None | Some(Value::Null) => None,
            Some(Value::String(source)) => Some(source.as_str()),
            Some(_) => return Err(ApiError::new(400, "\"source\" must be a string.")),
        };
        let before = self.entries.len();
        match source {
            Some(source) => self.entries.retain(|entry| entry.source != source),
            None => self.entries.clear(),
        }
        Ok(json!({ "cleared": before.saturating_sub(self.entries.len()) }))
    }

    pub fn clear_all(&mut self) -> bool {
        let had = !self.entries.is_empty();
        self.entries.clear();
        had
    }

    pub fn list(&self, now_ms: u64) -> Vec<ExternalAgentStatus> {
        self.entries
            .iter()
            .cloned()
            .map(|mut entry| {
                if entry.phase == "running" && now_ms.saturating_sub(entry.updated_ms) >= STALE_AFTER_MS {
                    entry.phase = "stale".into();
                }
                entry
            })
            .collect()
    }

    pub fn to_harness_sessions(&self, now_ms: u64) -> Vec<Session> {
        self.entries
            .iter()
            .filter_map(|entry| {
                let host_name = entry.host.as_deref().filter(|host| !host.is_empty())?;
                let agent = entry
                    .agent
                    .as_deref()
                    .filter(|kind| REMOTE_AGENTS.contains(kind))?;
                let stale = entry.phase == "running" && now_ms.saturating_sub(entry.updated_ms) >= STALE_AFTER_MS;
                let status = match entry.phase.as_str() {
                    "running" => Status::Working,
                    "waiting" => Status::Waiting,
                    "completed" => Status::Done,
                    "failed" => Status::Failed,
                    _ => return None,
                };
                let title = match entry.title.as_deref() {
                    Some(title) if !title.is_empty() => format!("{title} ({host_name})"),
                    _ => format!("{} ({host_name})", entry.name),
                };
                Some(Session::new(entry.id.clone())
                    .with_title(title)
                    .with_folder(entry.cwd.clone().unwrap_or_default())
                    .with_status(status)
                    .with_detail(entry.task_id.clone().unwrap_or_default())
                    .with_started_ms(entry.started_ms)
                    .with_updated_ms(entry.updated_ms)
                    .with_ended(false)
                    .with_agent(agent.to_owned())
                    .with_host(Host::default())
                    .with_remote(true)
                    .with_link(String::new())
                    .with_stale(stale)
                    .with_turn_ms(entry.updated_ms)
                    .with_last_prompt(String::new())
                    .with_listed(true)
                    .with_unseen(false))
            })
            .collect()
    }
}
