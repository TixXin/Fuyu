use serde::Serialize;
use serde_json::{json, Value};

use super::decision::{Agent, Kind, PLAN_TOOL, QUESTION_TOOL};

const MAX_SCOPE_ID_CHARS: usize = 256;
const MAX_SUMMARY_CHARS: usize = 240;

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
}

impl SessionAllow {
    pub(super) fn audit_scope(&self) -> String {
        self.rule.clone().unwrap_or_else(|| self.id.clone())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ResolvedSessionAllow {
    pub meta: SessionAllow,
    pub updated_permissions: Value,
}

pub(super) fn supports_session_allow(agent: Agent) -> bool {
    matches!(agent, Agent::ClaudeCode | Agent::Qoder | Agent::Qwen)
}

pub(super) fn extract_session_allow(
    agent: Agent,
    kind: Kind,
    tool_name: &str,
    suggestions: Option<&Value>,
) -> Option<ResolvedSessionAllow> {
    if kind != Kind::Permission || !supports_session_allow(agent) {
        return None;
    }
    if tool_name == QUESTION_TOOL || tool_name == PLAN_TOOL {
        return None;
    }
    extract_from_suggestions(agent, suggestions)
}

pub(super) fn session_allow_response(agent: Agent, suggestions: Option<&Value>) -> String {
    let Some(resolved) = extract_from_suggestions(agent, suggestions) else {
        return "{}".to_string();
    };
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": {
                "behavior": "allow",
                "updatedPermissions": resolved.updated_permissions,
            }
        }
    })
    .to_string()
}

fn extract_from_suggestions(agent: Agent, suggestions: Option<&Value>) -> Option<ResolvedSessionAllow> {
    if !supports_session_allow(agent) {
        return None;
    }
    let entries = suggestions?.as_array()?;
    if entries.len() != 1 {
        return None;
    }
    let entry = entries.first()?.as_object()?;
    match entry.get("type")?.as_str()? {
        "setMode" => extract_set_mode(entry),
        "addRules" => extract_add_rules(entry),
        _ => None,
    }
}

fn extract_set_mode(entry: &serde_json::Map<String, Value>) -> Option<ResolvedSessionAllow> {
    if !entry.keys().all(|key| matches!(key.as_str(), "type" | "mode" | "destination")) {
        return None;
    }
    if entry.get("mode")?.as_str()? != "acceptEdits" {
        return None;
    }
    finalize(
        SessionAllow {
            id: "mode:acceptEdits".to_owned(),
            kind: SessionAllowKind::AcceptEdits,
            summary: SessionAllowSummary {
                zh_cn: "本会话里改文件不再问".to_owned(),
                en: "File edits in this session without asking".to_owned(),
            },
            rule: None,
        },
        json!([{
            "type": "setMode",
            "mode": "acceptEdits",
            "destination": "session"
        }]),
    )
}

fn extract_add_rules(entry: &serde_json::Map<String, Value>) -> Option<ResolvedSessionAllow> {
    if !entry.keys().all(|key| matches!(key.as_str(), "type" | "rules" | "behavior" | "destination")) {
        return None;
    }
    match entry.get("behavior") {
        None => {}
        Some(value) if value.as_str() == Some("allow") => {}
        _ => return None,
    }
    let rules = entry.get("rules")?.as_array()?;
    if rules.len() != 1 {
        return None;
    }
    let rule_obj = rules.first()?.as_object()?;
    if !rule_obj.keys().all(|key| matches!(key.as_str(), "toolName" | "ruleContent")) {
        return None;
    }
    let rule_tool = clean_printable(rule_obj.get("toolName")?.as_str()?)?;
    if rule_tool.contains('*') {
        return None;
    }
    let rule_content = match rule_obj.get("ruleContent") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => Some(clean_printable(raw)?),
        _ => return None,
    };
    let meta = classify_rule(rule_tool, rule_content)?;
    let out_rule = match rule_content {
        Some(content) => json!({ "toolName": rule_tool, "ruleContent": content }),
        None => json!({ "toolName": rule_tool }),
    };
    finalize(
        meta,
        json!([{
            "type": "addRules",
            "rules": [out_rule],
            "behavior": "allow",
            "destination": "session"
        }]),
    )
}

fn classify_rule(tool_name: &str, rule_content: Option<&str>) -> Option<SessionAllow> {
    if is_command_tool(tool_name) {
        return classify_command_rule(tool_name, rule_content?);
    }
    if is_path_tool(tool_name) {
        return classify_path_rule(tool_name, rule_content?);
    }
    if tool_name == "WebFetch" {
        return classify_web_fetch_rule(rule_content?);
    }
    if rule_content.is_none() && is_scoped_mcp_tool(tool_name) {
        return Some(SessionAllow {
            id: format!("rule:{tool_name}"),
            kind: SessionAllowKind::Tool,
            summary: SessionAllowSummary {
                zh_cn: format!("本会话里调用工具 {tool_name}"),
                en: format!("Using tool {tool_name} in this session"),
            },
            rule: Some(tool_name.to_owned()),
        });
    }
    None
}

fn classify_command_rule(tool_name: &str, content: &str) -> Option<SessionAllow> {
    if let Some(raw_prefix) = content.strip_suffix(":*").or_else(|| content.strip_suffix(" *")) {
        let prefix = raw_prefix.trim();
        if !is_safe_command_prefix(prefix) {
            return None;
        }
        let rule = format!("{tool_name}({content})");
        return Some(SessionAllow {
            id: format!("rule:{rule}"),
            kind: SessionAllowKind::CommandPrefix,
            summary: SessionAllowSummary {
                zh_cn: format!("本会话里所有 {prefix} 开头的命令"),
                en: format!("Commands starting with {prefix} in this session"),
            },
            rule: Some(rule),
        });
    }
    if content.contains('*') || content == ":" || !content.chars().any(|ch| ch.is_ascii_alphanumeric()) {
        return None;
    }
    let rule = format!("{tool_name}({content})");
    Some(SessionAllow {
        id: format!("rule:{rule}"),
        kind: SessionAllowKind::CommandExact,
        summary: SessionAllowSummary {
            zh_cn: format!("本会话里再次运行 {content}"),
            en: format!("Running {content} again in this session"),
        },
        rule: Some(rule),
    })
}

fn is_safe_command_prefix(prefix: &str) -> bool {
    if prefix.is_empty() || prefix.contains('*') {
        return false;
    }
    if prefix.chars().any(|ch| matches!(ch, ';' | '|' | '&' | '`' | '$' | '(' | ')' | '<' | '>')) {
        return false;
    }
    let tokens: Vec<&str> = prefix.split_whitespace().collect();
    let Some(first_raw) = tokens.first() else {
        return false;
    };
    let first = first_raw.to_ascii_lowercase();
    if !first.chars().any(|ch| ch.is_ascii_alphanumeric()) {
        return false;
    }
    let base = first.rsplit(['/', '\\']).next().unwrap_or(&first);
    let prog = base.strip_suffix(".exe").unwrap_or(base);
    if matches!(
        prog,
        "sh" | "bash"
            | "zsh"
            | "fish"
            | "dash"
            | "ksh"
            | "csh"
            | "tcsh"
            | "cmd"
            | "powershell"
            | "pwsh"
            | "sudo"
            | "su"
            | "doas"
            | "env"
            | "xargs"
            | "eval"
            | "exec"
            | "command"
            | "builtin"
            | "nohup"
            | "timeout"
            | "time"
            | "nice"
            | "stdbuf"
            | "watch"
            | "setsid"
            | "ionice"
            | "flock"
    ) {
        return false;
    }
    if matches!(prog, "npx" | "bunx" | "dlx") {
        return tokens[1..].iter().any(|tok| !tok.starts_with('-'));
    }
    if matches!(prog, "pnpm" | "yarn" | "npm" | "direnv" | "devbox" | "mise" | "docker") {
        if let Some(sub) = tokens.get(1).map(|tok| tok.to_ascii_lowercase()) {
            if matches!(sub.as_str(), "exec" | "dlx") || (prog == "devbox" && sub == "run") {
                return tokens.get(2..).is_some_and(|rest| rest.iter().any(|tok| !tok.starts_with('-')));
            }
        }
    }
    true
}

fn classify_path_rule(tool_name: &str, content: &str) -> Option<SessionAllow> {
    if !is_safe_path_rule(content) {
        return None;
    }
    let rule = format!("{tool_name}({content})");
    Some(SessionAllow {
        id: format!("rule:{rule}"),
        kind: SessionAllowKind::Path,
        summary: SessionAllowSummary {
            zh_cn: format!("本会话里对 {content} 的 {tool_name}"),
            en: format!("{tool_name} on {content} in this session"),
        },
        rule: Some(rule),
    })
}

fn is_safe_path_rule(content: &str) -> bool {
    if content.starts_with('!')
        || content == ".."
        || content.starts_with("../")
        || content.starts_with("..\\")
        || content.starts_with("//**")
    {
        return false;
    }
    if matches!(
        content,
        "*" | "**"
            | "/***"
            | "/"
            | "/*"
            | "/**"
            | "//"
            | "//*"
            | "//**"
            | "~"
            | "~/"
            | "~/*"
            | "~/**"
            | "."
            | "./"
            | "./*"
            | "./**"
    ) {
        return false;
    }
    if !content.chars().any(char::is_alphanumeric) {
        return false;
    }
    if let Some(rest) = content.strip_prefix("~/") {
        let first = rest.split('/').next().unwrap_or_default();
        if first.is_empty() || first.contains('*') {
            return false;
        }
    }
    if let Some(rest) = content.strip_prefix("//") {
        let concrete = rest
            .split('/')
            .filter(|seg| !seg.is_empty() && *seg != "." && *seg != ".." && !seg.contains('*'))
            .count();
        if concrete < 2 {
            return false;
        }
    }
    true
}

fn classify_web_fetch_rule(content: &str) -> Option<SessionAllow> {
    let domain = content.strip_prefix("domain:")?.trim().trim_end_matches('.');
    if !is_safe_domain(domain) {
        return None;
    }
    let rule = format!("WebFetch({content})");
    Some(SessionAllow {
        id: format!("rule:{rule}"),
        kind: SessionAllowKind::Tool,
        summary: SessionAllowSummary {
            zh_cn: format!("本会话里抓取 {domain} 的网页"),
            en: format!("WebFetch from {domain} in this session"),
        },
        rule: Some(rule),
    })
}

fn is_safe_domain(domain: &str) -> bool {
    let base = domain.strip_prefix("*.").unwrap_or(domain);
    if base.is_empty() || base.contains('*') {
        return false;
    }
    let labels: Vec<&str> = base.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        })
}

fn is_scoped_mcp_tool(tool_name: &str) -> bool {
    let Some(rest) = tool_name.strip_prefix("mcp__") else {
        return false;
    };
    let Some((server, tool)) = rest.split_once("__") else {
        return false;
    };
    if server.is_empty() || tool.is_empty() {
        return false;
    }
    let valid_chars = |part: &str| part.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-');
    if !valid_chars(server) || !valid_chars(tool) {
        return false;
    }
    let leaf = tool.rsplit("__").next().unwrap_or(tool).to_ascii_lowercase();
    !matches!(
        leaf.as_str(),
        "bash"
            | "shell"
            | "powershell"
            | "pwsh"
            | "cmd"
            | "terminal"
            | "exec"
            | "exec_command"
            | "run_command"
            | "run_shell_command"
            | "web_fetch"
            | "webfetch"
    )
}

fn is_command_tool(tool_name: &str) -> bool {
    matches!(
        tool_name.to_ascii_lowercase().as_str(),
        "bash" | "powershell" | "monitor" | "run_shell_command" | "shell" | "cmd" | "terminal" | "exec_command"
    )
}

fn is_path_tool(tool_name: &str) -> bool {
    matches!(tool_name, "Edit" | "MultiEdit" | "Write" | "Read" | "NotebookEdit")
}

fn clean_printable(raw: &str) -> Option<&str> {
    if raw.chars().any(char::is_control) {
        return None;
    }
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn finalize(meta: SessionAllow, updated_permissions: Value) -> Option<ResolvedSessionAllow> {
    let valid_len = |text: &str, max: usize| !text.is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control);
    if !valid_len(&meta.id, MAX_SCOPE_ID_CHARS)
        || !valid_len(&meta.summary.zh_cn, MAX_SUMMARY_CHARS)
        || !valid_len(&meta.summary.en, MAX_SUMMARY_CHARS)
        || meta.rule.as_deref().is_some_and(|rule| !valid_len(rule, MAX_SUMMARY_CHARS))
    {
        return None;
    }
    Some(ResolvedSessionAllow { meta, updated_permissions })
}

#[cfg(test)]
#[path = "session_allow_tests.rs"]
mod tests;
