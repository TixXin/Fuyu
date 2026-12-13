use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::compat::{compat_input, compat_reply, Reply};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Agent {
    ClaudeCode,
    Codex,
    Workbuddy,
    Dsh,
    Opencode,
    Qoder,
    Codebuddy,
    Qwen,
    Trae,
    TraeCn,
    Zcode,
    Mimo,
    Copilot,
    Droid,
    Pi,
    Cursor,
    Antigravity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Permission,
    Question,
}

pub(super) const QUESTION_PATH: &str = "/claude/ask-user-question";
pub(super) const QUESTION_TOOL: &str = "AskUserQuestion";
pub(super) const ACTIVITY_PATH: &str = "/claude/activity";

pub(super) const AGENTS: [Agent; 16] = [
    Agent::ClaudeCode,
    Agent::Codex,
    Agent::Workbuddy,
    Agent::Dsh,
    Agent::Opencode,
    Agent::Qoder,
    Agent::Codebuddy,
    Agent::Qwen,
    Agent::Trae,
    Agent::TraeCn,
    Agent::Zcode,
    Agent::Mimo,
    Agent::Copilot,
    Agent::Droid,
    Agent::Pi,
    Agent::Cursor,
];

pub(super) const SUBMITTABLE: [Agent; 1] = [Agent::Antigravity];

pub(super) fn submittable(id: &str) -> Option<Agent> {
    SUBMITTABLE.into_iter().find(|agent| agent.id() == id)
}

pub fn can_approve_provider(provider: &str) -> bool {
    AGENTS
        .iter()
        .any(|agent| agent.id() == provider && !matches!(agent, Agent::Cursor))
}

pub(super) fn route(path: &str) -> Option<(Agent, Kind)> {
    if path == "/dsh/pre-tool-use" {
        return Some((Agent::Dsh, Kind::Permission));
    }
    AGENTS.into_iter().find_map(|agent| {
        if agent.path() == path {
            Some((agent, Kind::Permission))
        } else {
            (agent.question_path() == Some(path)).then_some((agent, Kind::Question))
        }
    })
}

impl Agent {
    pub(super) fn path(self) -> &'static str {
        match self {
            Self::ClaudeCode => "/claude/permission-request",
            Self::Codex => "/codex/permission-request",
            Self::Workbuddy => "/workbuddy/permission-request",
            Self::Dsh => "/dsh/permission",
            Self::Opencode => "/opencode/permission",
            Self::Mimo => "/mimo/permission",
            Self::Pi => "/pi/permission",
            Self::Qoder => "/qoder/permission-request",
            Self::Zcode => "/zcode/permission-request",
            Self::Codebuddy => "/codebuddy/permission-request",
            Self::Qwen => "/qwen/permission-request",
            Self::Trae => "/trae/pre-tool-use",
            Self::TraeCn => "/traeCn/pre-tool-use",
            Self::Copilot => "/copilot/permission-request",
            Self::Droid => "/droid/pre-tool-use",
            Self::Cursor => "/cursor/permission",
            Self::Antigravity => "/antigravity/submitted",
        }
    }

    pub(super) fn question_path(self) -> Option<&'static str> {
        match self {
            Self::ClaudeCode => Some(QUESTION_PATH),
            Self::Opencode => Some("/opencode/question"),
            Self::Mimo => Some("/mimo/question"),
            Self::Zcode => Some("/zcode/ask-user-question"),
            _ => None,
        }
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claudeCode",
            Self::Codex => "codex",
            Self::Workbuddy => "workbuddy",
            Self::Dsh => "dsh",
            Self::Opencode => "opencode",
            Self::Mimo => "mimo",
            Self::Pi => "pi",
            Self::Qoder => "qoder",
            Self::Zcode => "zcode",
            Self::Codebuddy => "codebuddy",
            Self::Qwen => "qwen",
            Self::Trae => "trae",
            Self::TraeCn => "traeCn",
            Self::Copilot => "copilot",
            Self::Droid => "droid",
            Self::Cursor => "cursor",
            Self::Antigravity => "antigravity",
        }
    }

    pub(super) fn lacks_waiting_event(self) -> bool {
        matches!(self, Self::Dsh | Self::Trae | Self::TraeCn | Self::Droid | Self::Cursor | Self::Antigravity)
    }

    pub(super) fn lacks_waiting_while(self, kind: Kind) -> bool {
        self.lacks_waiting_event() || (kind == Kind::Question && self == Self::Zcode)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct HookInput {
    pub session_id: String,
    pub cwd: Option<String>,
    pub tool_name: String,
    pub tool_input: Value,
    pub permission_suggestions: Option<Value>,
    pub agent_id: Option<String>,
    pub remote_host: Option<String>,
}

impl HookInput {
    #[cfg(test)]
    pub(super) fn parse(body: &[u8]) -> Result<Self, &'static str> {
        Self::from_value(&serde_json::from_slice(body).map_err(|_| "The body is not JSON.")?)
    }

    fn from_value(input: &Value) -> Result<Self, &'static str> {
        let text = |key: &str| text_field(input, key);
        Ok(Self {
            session_id: text("session_id").ok_or("No session_id.")?,
            cwd: text("cwd"),
            tool_name: text("tool_name").ok_or("No tool_name.")?,
            tool_input: input["tool_input"].clone(),
            permission_suggestions: Some(input["permission_suggestions"].clone()).filter(|value| !value.is_null()),
            agent_id: text("agent_id"),
            remote_host: None,
        })
    }

    pub(super) fn parse_for(agent: Agent, body: &[u8]) -> Result<Self, &'static str> {
        match agent {
            Agent::Opencode | Agent::Mimo | Agent::Pi => super::opencode::plugin_input(body),
            Agent::Cursor => cursor_input(body),
            Agent::Trae | Agent::TraeCn => {
                let mut input: Value = serde_json::from_slice(body).map_err(|_| "The body is not JSON.")?;
                if let Some(fields) = input.as_object_mut() {
                    fields.remove("agent_id");
                }
                Self::from_value(&input)
            }
            _ => {
                let mut input: Value = serde_json::from_slice(body).map_err(|_| "The body is not JSON.")?;
                compat_input(agent.id(), &mut input);
                Self::from_value(&input)
            }
        }
    }

    pub(super) fn parse_request(agent: Agent, kind: Kind, body: &[u8]) -> Result<Self, &'static str> {
        match (agent, kind) {
            (Agent::Opencode | Agent::Mimo, Kind::Question) => super::opencode::question_input(body),
            _ => Self::parse_for(agent, body),
        }
    }

    pub(super) fn is_question(&self) -> bool {
        self.tool_name == QUESTION_TOOL
    }
}

pub(super) fn codex_reviews_its_own_approvals(input: &HookInput, body: &[u8]) -> bool {
    let rollout = input
        .remote_host
        .is_none()
        .then(|| serde_json::from_slice::<Value>(body).ok())
        .flatten()
        .and_then(|body| text_field(&body, "transcript_path"))
        .map(PathBuf::from);
    super::compat::codex_reviews_its_own_approvals(&input.session_id, rollout.as_deref())
}

fn text_field(input: &Value, key: &str) -> Option<String> {
    input[key].as_str().filter(|value| !value.is_empty()).map(str::to_string)
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Activity {
    pub session_id: String,
    pub agent_id: Option<String>,
    pub settled: Settled,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Settled {
    ToolCall { tool_name: String, tool_input: Value },
    Turn,
}

impl Activity {
    pub(super) fn parse(body: &[u8]) -> Result<Option<Self>, &'static str> {
        let input: Value = serde_json::from_slice(body).map_err(|_| "The body is not JSON.")?;
        let session_id = text_field(&input, "session_id").ok_or("No session_id.")?;
        let agent_id = text_field(&input, "agent_id");
        let settled = match input["hook_event_name"].as_str().unwrap_or_default() {
            "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => Settled::ToolCall {
                tool_name: text_field(&input, "tool_name").ok_or("No tool_name.")?,
                tool_input: input["tool_input"].clone(),
            },
            "Stop" | "UserPromptSubmit" => return Ok(Some(Self { session_id, agent_id: None, settled: Settled::Turn })),
            "SubagentStop" if agent_id.is_some() => Settled::Turn,
            _ => return Ok(None),
        };
        Ok(Some(Self { session_id, agent_id, settled }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Allow,
    Deny,
    AllowSession,
    AllowAlways,
    AcceptEdits,
    Terminal,
    Answer,
}

impl Decision {
    pub(super) fn fits(self, kind: Kind) -> bool {
        match kind {
            Kind::Permission => self != Self::Answer,
            Kind::Question => matches!(self, Self::Answer | Self::Terminal),
        }
    }
}

pub type Answers = std::collections::BTreeMap<String, String>;

const DEFAULT_DENY_MESSAGE: &str = "Denied in Fuyu";

pub(super) fn hook_response(decision: Option<Decision>, message: Option<&str>, suggestions: Option<&Value>) -> String {
    let decision = match decision {
        None | Some(Decision::Terminal | Decision::Answer) => return "{}".to_string(),
        Some(Decision::AllowSession) => return super::session_allow::session_allow_response(Agent::ClaudeCode, suggestions),
        Some(Decision::Allow) => json!({ "behavior": "allow" }),
        Some(Decision::AllowAlways) => match suggestions.and_then(session_only) {
            Some(rules) => json!({ "behavior": "allow", "updatedPermissions": rules }),
            None => json!({ "behavior": "allow" }),
        },
        Some(Decision::AcceptEdits) => json!({
            "behavior": "allow",
            "updatedPermissions": [{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }],
        }),
        Some(Decision::Deny) => json!({
            "behavior": "deny",
            "message": message.map(str::trim).filter(|text| !text.is_empty()).unwrap_or(DEFAULT_DENY_MESSAGE),
        }),
    };
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string()
}

pub(super) const PLAN_TOOL: &str = "ExitPlanMode";

pub(super) fn plan_response(decision: Option<Decision>, message: Option<&str>, tool_input: &Value) -> String {
    let reply = hook_response(decision, message, None);
    if !matches!(decision, Some(Decision::Allow | Decision::AllowAlways | Decision::AcceptEdits)) {
        return reply;
    }
    let mut value: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
    value["hookSpecificOutput"]["decision"]["updatedInput"] = tool_input.clone();
    value.to_string()
}

pub(super) fn permission_response(
    agent: Agent,
    decision: Option<Decision>,
    message: Option<&str>,
    suggestions: Option<&Value>,
) -> String {
    if decision == Some(Decision::AllowSession) {
        return super::session_allow::session_allow_response(agent, suggestions);
    }
    let reason = || message.map(str::trim).filter(|text| !text.is_empty()).unwrap_or(DEFAULT_DENY_MESSAGE);
    if let Some(reply) = compat_reply(agent.id()) {
        return match reply {
            Reply::PermissionRequest => hook_response(decision, message, suggestions),
            Reply::PreToolUse(_) => pre_tool_use_response(decision, reason()),
            Reply::Behavior => behavior_response(decision, reason()),
            Reply::None => "{}".to_string(),
        };
    }
    match agent {
        Agent::ClaudeCode | Agent::Codex | Agent::Workbuddy | Agent::Qoder | Agent::Codebuddy | Agent::Qwen | Agent::Zcode => {
            hook_response(decision, message, suggestions)
        }
        Agent::Dsh => match decision {
            Some(Decision::Allow | Decision::AllowAlways | Decision::AcceptEdits) => json!({
                "outcome": "allowed-once",
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "allow",
                }
            })
            .to_string(),
            Some(Decision::Deny) => json!({
                "outcome": "rejected",
                "reason": reason(),
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": reason(),
                }
            })
            .to_string(),
            _ => "{}".to_string(),
        },
        Agent::Trae | Agent::TraeCn | Agent::Droid => pre_tool_use_response(decision, reason()),
        Agent::Copilot => behavior_response(decision, reason()),
        Agent::Cursor => cursor_permission(decision, reason()),
        Agent::Opencode | Agent::Mimo | Agent::Pi => super::opencode::plugin_response(decision, message),
        Agent::Antigravity => "{}".to_string(),
    }
}

fn cursor_input(body: &[u8]) -> Result<HookInput, &'static str> {
    let input: Value = serde_json::from_slice(body).map_err(|_| "The body is not JSON.")?;
    let session_id = text_field(&input, "conversation_id")
        .or_else(|| text_field(&input, "session_id"))
        .ok_or("No conversation_id.")?;
    let cwd = text_field(&input, "cwd").or_else(|| {
        input["workspace_roots"]
            .as_array()
            .and_then(|paths| paths.iter().find_map(|path| path.as_str().map(str::to_string)))
    });
    let command = text_field(&input, "command");
    let tool_name = text_field(&input, "tool_name").or_else(|| command.as_ref().map(|_| "Shell".to_string())).ok_or("No tool_name.")?;
    Ok(HookInput {
        session_id,
        cwd,
        tool_name,
        tool_input: cursor_tool_input(&input, command),
        permission_suggestions: None,
        agent_id: None,
        remote_host: None,
    })
}

fn cursor_tool_input(input: &Value, command: Option<String>) -> Value {
    match &input["tool_input"] {
        Value::Object(_) => input["tool_input"].clone(),
        Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| json!({ "input": text })),
        _ => command.map(|command| json!({ "command": command })).unwrap_or(Value::Null),
    }
}

fn cursor_permission(decision: Option<Decision>, reason: &str) -> String {
    match decision {
        Some(Decision::Allow | Decision::AllowAlways | Decision::AcceptEdits) => json!({ "permission": "allow" }).to_string(),
        Some(Decision::Deny) => json!({ "permission": "deny", "user_message": reason, "agent_message": reason }).to_string(),
        None | Some(Decision::Terminal | Decision::Answer | Decision::AllowSession) => json!({ "permission": "ask" }).to_string(),
    }
}

pub(super) fn pre_tool_use_response(decision: Option<Decision>, reason: &str) -> String {
    let (decision, reason) = match decision {
        Some(Decision::Allow | Decision::AllowAlways | Decision::AcceptEdits) => ("allow", None),
        Some(Decision::Deny) => ("deny", Some(reason)),
        Some(Decision::Terminal) => ("ask", None),
        None | Some(Decision::Answer | Decision::AllowSession) => return "{}".to_string(),
    };
    let mut output = json!({ "hookEventName": "PreToolUse", "permissionDecision": decision });
    if let Some(reason) = reason {
        output["permissionDecisionReason"] = json!(reason);
    }
    json!({ "hookSpecificOutput": output }).to_string()
}

pub(super) fn behavior_response(decision: Option<Decision>, reason: &str) -> String {
    match decision {
        Some(Decision::Allow | Decision::AllowAlways | Decision::AcceptEdits) => json!({ "behavior": "allow" }).to_string(),
        Some(Decision::Deny) => json!({ "behavior": "deny", "message": reason, "interrupt": false }).to_string(),
        None | Some(Decision::Terminal | Decision::Answer | Decision::AllowSession) => "{}".to_string(),
    }
}

pub(super) fn question_reply(agent: Agent, answers: Option<&Answers>, tool_input: &Value) -> String {
    match agent {
        Agent::Opencode | Agent::Mimo => super::opencode::question_response(answers, tool_input),
        _ => question_response(answers, tool_input),
    }
}

pub(super) fn question_response(answers: Option<&Answers>, tool_input: &Value) -> String {
    let Some(answers) = answers.filter(|answers| !answers.is_empty()) else {
        return "{}".to_string();
    };
    let mut input = tool_input.as_object().cloned().unwrap_or_default();
    input.insert("answers".into(), json!(answers));
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": input,
        }
    })
    .to_string()
}

fn session_only(suggestions: &Value) -> Option<Value> {
    let rules: Vec<Value> = suggestions
        .as_array()?
        .iter()
        .filter_map(Value::as_object)
        .map(|rule| {
            let mut rule: Map<String, Value> = rule.clone();
            rule.insert("destination".into(), Value::from("session"));
            Value::Object(rule)
        })
        .collect();
    (!rules.is_empty()).then_some(Value::Array(rules))
}
