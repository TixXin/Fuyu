use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::{
    decision::{Agent, Kind, PLAN_TOOL, QUESTION_TOOL},
    rule_text::reads_as_written,
    session_commands::command_scope,
    session_paths::path_scope_allowed,
    session_tools::{public_host, reading_mcp_tool},
};

const MAX_SCOPE_ID_CHARS: usize = 256;
const MAX_SUMMARY_CHARS: usize = 240;
const AUDIT_HEAD_CHARS: usize = 32;
const EDIT_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SessionAllowKind {
    CommandPrefix,
    CommandExact,
    Path,
    Tool,
    AcceptEdits,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct SessionAllowSummary {
    #[serde(rename = "zh-CN")]
    pub zh_cn: String,
    pub en: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SessionAllow {
    pub id: String,
    pub kind: SessionAllowKind,
    pub summary: SessionAllowSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub rule: Option<String>,
    #[serde(skip)]
    pub(super) updates: Value,
}

impl SessionAllow {
    pub(super) fn audit_scope(&self) -> String {
        match (&self.rule, self.kind) {
            (Some(rule), SessionAllowKind::CommandExact) => shortened(rule),
            (Some(rule), _) => rule.clone(),
            (None, _) => self.id.clone(),
        }
    }
}

pub(super) struct Asked<'a> {
    pub agent: Agent,
    pub kind: Kind,
    pub tool_name: &'a str,
    pub cwd: Option<&'a str>,
    pub suggestions: Option<&'a Value>,
}

pub(super) fn shortened(scope: &str) -> String {
    if scope.chars().count() <= AUDIT_HEAD_CHARS {
        return scope.to_owned();
    }
    let head: String = scope.chars().take(AUDIT_HEAD_CHARS).collect();
    let digest: String = Sha256::digest(scope.as_bytes()).iter().take(4).map(|byte| format!("{byte:02x}")).collect();
    format!("{head}… #{digest}")
}

pub(super) fn extract_session_allow(asked: &Asked<'_>) -> Option<SessionAllow> {
    if asked.kind != Kind::Permission || !matches!(asked.agent, Agent::ClaudeCode | Agent::Qoder) {
        return None;
    }
    if asked.tool_name == QUESTION_TOOL || asked.tool_name == PLAN_TOOL {
        return None;
    }
    let [entry] = asked.suggestions?.as_array()?.as_slice() else {
        return None;
    };
    let entry = entry.as_object()?;
    let allow = match entry.get("type")?.as_str()? {
        "setMode" => accept_edits(asked, entry),
        "addRules" => added_rule(asked, entry),
        _ => None,
    }?;
    let fits = |text: &str, max: usize| text.chars().count() <= max;
    (fits(&allow.id, MAX_SCOPE_ID_CHARS)
        && fits(&allow.summary.zh_cn, MAX_SUMMARY_CHARS)
        && fits(&allow.summary.en, MAX_SUMMARY_CHARS)
        && allow.rule.as_deref().is_none_or(|rule| fits(rule, MAX_SUMMARY_CHARS)))
    .then_some(allow)
}

pub(super) fn session_allow_response(allow: Option<&SessionAllow>) -> String {
    let Some(allow) = allow else {
        return "{}".to_string();
    };
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": { "behavior": "allow", "updatedPermissions": allow.updates },
        }
    })
    .to_string()
}

fn only_keys(fields: &Map<String, Value>, known: &[&str]) -> bool {
    fields.keys().all(|key| known.contains(&key.as_str()))
}

fn accept_edits(asked: &Asked<'_>, entry: &Map<String, Value>) -> Option<SessionAllow> {
    if asked.agent != Agent::ClaudeCode || !EDIT_TOOLS.contains(&asked.tool_name) {
        return None;
    }
    if !only_keys(entry, &["type", "mode", "destination"]) || entry.get("mode")?.as_str()? != "acceptEdits" {
        return None;
    }
    Some(SessionAllow {
        id: "mode:acceptEdits".to_owned(),
        kind: SessionAllowKind::AcceptEdits,
        summary: SessionAllowSummary {
            zh_cn: "本会话里改文件、删除和移动项目内的文件都不再问".to_owned(),
            en: "Editing, deleting and moving files in the project without asking in this session".to_owned(),
        },
        rule: None,
        updates: json!([{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }]),
    })
}

fn added_rule(asked: &Asked<'_>, entry: &Map<String, Value>) -> Option<SessionAllow> {
    if !only_keys(entry, &["type", "rules", "behavior", "destination"]) || entry.get("behavior")?.as_str()? != "allow" {
        return None;
    }
    let [rule] = entry.get("rules")?.as_array()?.as_slice() else {
        return None;
    };
    let rule = rule.as_object()?;
    if !only_keys(rule, &["toolName", "ruleContent"]) {
        return None;
    }
    let tool = rule.get("toolName")?.as_str()?;
    let content = match rule.get("ruleContent") {
        None => None,
        Some(content) => Some(content.as_str().filter(|content| reads_as_written(content))?),
    };
    if !same_tool(asked.tool_name, tool) {
        return None;
    }
    let (kind, summary) = described(asked, tool, content)?;
    let written = content.map_or_else(|| tool.to_owned(), |content| format!("{tool}({content})"));
    let applied = match content {
        Some(content) => json!({ "toolName": tool, "ruleContent": content }),
        None => json!({ "toolName": tool }),
    };
    Some(SessionAllow {
        id: format!("rule:{written}"),
        kind,
        summary,
        rule: Some(written),
        updates: json!([{ "type": "addRules", "rules": [applied], "behavior": "allow", "destination": "session" }]),
    })
}

fn same_tool(asked: &str, rule: &str) -> bool {
    asked == rule || (rule == "Edit" && EDIT_TOOLS.contains(&asked))
}

fn described(asked: &Asked<'_>, tool: &str, content: Option<&str>) -> Option<(SessionAllowKind, SessionAllowSummary)> {
    let claude = asked.agent == Agent::ClaudeCode;
    let summary = |zh_cn: String, en: String| SessionAllowSummary { zh_cn, en };
    match (tool, content) {
        ("Bash" | "PowerShell", Some(content)) => {
            let scope = command_scope(content, claude && tool == "Bash")?;
            let shown = scope.shown;
            if scope.prefix {
                return Some((
                    SessionAllowKind::CommandPrefix,
                    summary(format!("本会话里所有 {shown} 开头的命令"), format!("Commands starting with {shown} in this session")),
                ));
            }
            let (zh_note, en_note) = if scope.project_code { ("（会执行项目里的代码）", " (runs code from the project)") } else { ("", "") };
            Some((
                SessionAllowKind::CommandExact,
                summary(format!("本会话里再次运行 {shown}{zh_note}"), format!("Running {shown} again in this session{en_note}")),
            ))
        }
        ("Edit" | "Read", Some(content)) if path_scope_allowed(content, asked.cwd) => {
            let (zh_verb, en_verb) = if tool == "Edit" { ("编辑", "Editing") } else { ("读取", "Reading") };
            Some((SessionAllowKind::Path, summary(format!("本会话里{zh_verb} {content}"), format!("{en_verb} {content} in this session"))))
        }
        ("WebFetch", Some(content)) if claude => {
            let host = content.strip_prefix("domain:").filter(|host| public_host(host))?;
            Some((SessionAllowKind::Tool, summary(format!("本会话里抓取 {host} 的网页"), format!("Fetching pages from {host} in this session"))))
        }
        (_, None) if reading_mcp_tool(tool) => {
            Some((SessionAllowKind::Tool, summary(format!("本会话里调用工具 {tool}"), format!("Using tool {tool} in this session"))))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "session_allow_tests.rs"]
mod tests;
