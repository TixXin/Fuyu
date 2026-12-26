use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::shell::{segments, starts_with_rule};

pub const WATCHED_TOOL: &str = "run_command";
pub const QUESTION_TOOL: &str = "ask_question";
pub const MAX_READ_CHARS: usize = 16 * 1024;
pub const MAX_PREFIXES: usize = 50;
pub const MAX_PREFIX_CHARS: usize = 200;
pub const MAX_RECENT: usize = 6;
pub const MAX_RECENT_COMMAND_CHARS: usize = 200;
pub const DENY_REASON: &str = "Denied on the Fuyu island";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Turbo,
    Triage,
    Strict,
}

impl Mode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "turbo" => Some(Self::Turbo),
            "triage" => Some(Self::Triage),
            "strict" => Some(Self::Strict),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Turbo => "turbo",
            Self::Triage => "triage",
            Self::Strict => "strict",
        }
    }

    pub fn stops_commands(self) -> bool {
        self != Self::Turbo
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub mode: Mode,
    pub skip_read_only: bool,
    pub follow_cli_rules: bool,
    pub allow_prefixes: Vec<String>,
    pub allow_cloud_ai: bool,
    pub prefixes_clipped: bool,
    pub mode_invalid: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::Turbo,
            skip_read_only: true,
            follow_cli_rules: true,
            allow_prefixes: Vec::new(),
            allow_cloud_ai: false,
            prefixes_clipped: false,
            mode_invalid: false,
        }
    }
}

impl Config {
    pub fn strictest() -> Self {
        Self {
            mode: Mode::Strict,
            skip_read_only: true,
            follow_cli_rules: false,
            allow_prefixes: Vec::new(),
            allow_cloud_ai: false,
            prefixes_clipped: false,
            mode_invalid: false,
        }
    }

    pub fn read(env: &Env) -> Self {
        let raw_mode: String = env.setting("mode");
        let (mode, mode_invalid) = match Mode::parse(raw_mode.trim()) {
            Some(mode) => (mode, false),
            None if raw_mode.trim().is_empty() => (Mode::Turbo, false),
            None => (Mode::Strict, true),
        };
        let raw_prefixes: String = env.setting("allowPrefixes");
        let (allow_prefixes, prefixes_clipped) = normalize_prefix_lines(&raw_prefixes);
        Self {
            mode,
            skip_read_only: env.setting("skipReadOnly"),
            follow_cli_rules: env.setting("followCliRules"),
            allow_prefixes,
            allow_cloud_ai: env.setting("allowCloudAi"),
            prefixes_clipped,
            mode_invalid,
        }
    }
}

pub fn collapse_spaces(raw: &str) -> String {
    let mut out = String::new();
    for word in raw.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

pub fn normalize_prefix_lines(text: &str) -> (Vec<String>, bool) {
    let mut seen = Vec::new();
    let mut clipped = false;
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !raw_line.is_empty() {
                clipped = true;
            }
            continue;
        }
        let prefix = collapse_spaces(trimmed);
        if prefix.chars().count() > MAX_PREFIX_CHARS {
            clipped = true;
            continue;
        }
        if seen.contains(&prefix) {
            continue;
        }
        if seen.len() >= MAX_PREFIXES {
            clipped = true;
            continue;
        }
        seen.push(prefix);
    }
    (seen, clipped)
}

pub fn normalize_prefixes_value(raw: &Value) -> Option<(Vec<String>, bool)> {
    let list = raw.as_array()?;
    let mut seen = Vec::new();
    let mut clipped = false;
    for item in list {
        let Some(text) = item.as_str() else {
            clipped = true;
            continue;
        };
        let prefix = collapse_spaces(text);
        if prefix.is_empty() || prefix.chars().count() > MAX_PREFIX_CHARS {
            clipped = true;
            continue;
        }
        if seen.contains(&prefix) {
            continue;
        }
        if seen.len() >= MAX_PREFIXES {
            clipped = true;
            continue;
        }
        seen.push(prefix);
    }
    Some((seen, clipped))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VerdictTag {
    Allow,
    Deny,
    Ask,
    Skipped,
    Low,
    NoAi,
    Unanswered,
}

impl VerdictTag {
    pub fn text_key(self) -> &'static str {
        match self {
            Self::Allow => "recent.allow",
            Self::Deny => "recent.deny",
            Self::Ask => "recent.ask",
            Self::Skipped => "recent.skipped",
            Self::Low => "recent.low",
            Self::NoAi => "recent.noAi",
            Self::Unanswered => "recent.unanswered",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentCall {
    pub at_ms: u64,
    pub command: String,
    pub verdict: VerdictTag,
}

pub fn remember_recent(recent: &mut Vec<RecentCall>, at_ms: u64, command: &str, verdict: VerdictTag) {
    let clipped: String = command.chars().take(MAX_RECENT_COMMAND_CHARS).collect();
    recent.insert(0, RecentCall { at_ms, command: clipped, verdict });
    recent.truncate(MAX_RECENT);
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AiInfo {
    pub ready: bool,
    pub local: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliRules {
    pub always_proceed: bool,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

fn extract_command_rule(item: &str) -> Option<String> {
    let trimmed = item.trim();
    let inner = trimmed.strip_prefix("command(")?.strip_suffix(')')?.trim();
    (!inner.is_empty()).then(|| inner.to_owned())
}

pub fn parse_cli_rules(raw: &Value) -> CliRules {
    let Some(obj) = raw.as_object() else {
        return CliRules::default();
    };
    let always_proceed = obj.get("toolPermission").and_then(Value::as_str) == Some("always-proceed");
    let perms = obj.get("permissions").and_then(Value::as_object);
    let list_of = |key: &str| -> Vec<String> {
        perms
            .and_then(|map| map.get(key))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(extract_command_rule)
            .collect()
    };
    CliRules {
        always_proceed,
        allow: list_of("allow"),
        deny: list_of("deny"),
    }
}

pub fn cli_decides_alone(command: &str, rules: &CliRules, system: &str) -> bool {
    if rules.always_proceed {
        return true;
    }
    if command.len() > MAX_READ_CHARS * 4 || command.chars().count() > MAX_READ_CHARS {
        return false;
    }
    let parts = segments(command, system);
    if parts.is_empty() {
        return false;
    }
    if parts.iter().any(|part| rules.deny.iter().any(|prefix| starts_with_rule(part, prefix))) {
        return true;
    }
    parts.iter().all(|part| rules.allow.iter().any(|prefix| starts_with_rule(part, prefix)))
}

pub fn is_cli_session(transcript_path: Option<&str>) -> bool {
    let Some(path) = transcript_path else { return false };
    let normalized = path.replace('\\', "/");
    normalized.contains("/.gemini/antigravity-cli/")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCall {
    pub session_id: String,
    pub cwd: String,
    pub tool_name: String,
    pub command: String,
    pub args: Map<String, Value>,
    pub transcript_path: Option<String>,
}

fn non_empty(value: Option<&Value>) -> Option<String> {
    let text = value?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

pub fn clean_workspace_path(raw: &str) -> String {
    match raw.strip_prefix("file:///") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_owned(),
        Some(rest) => format!("/{rest}"),
        None => raw.to_owned(),
    }
}

pub fn parse_tool_call(raw: &str, fallback_cwd: &str) -> Option<ParsedCall> {
    let clean = raw.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(clean).ok()?;
    let obj = value.as_object()?;
    let session_id = non_empty(obj.get("conversationId")).or_else(|| non_empty(obj.get("session_id")))?;
    let (raw_name, args) = if let Some(call) = obj.get("toolCall").and_then(Value::as_object) {
        let name = non_empty(call.get("name"))?;
        let args = call.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
        (name, args)
    } else {
        let name = non_empty(obj.get("tool_name"))?;
        let args = obj.get("tool_input").and_then(Value::as_object).cloned().unwrap_or_default();
        (name, args)
    };
    let tool_name = raw_name.rsplit("__").next().unwrap_or(&raw_name).trim().to_owned();
    if tool_name.is_empty() {
        return None;
    }
    let workspace = obj
        .get("workspacePaths")
        .and_then(Value::as_array)
        .and_then(|items| items.iter().find_map(|item| non_empty(Some(item))))
        .map(|path| clean_workspace_path(&path));
    let cwd = non_empty(obj.get("cwd"))
        .or_else(|| non_empty(args.get("Cwd")))
        .or_else(|| non_empty(args.get("cwd")))
        .or(workspace)
        .unwrap_or_else(|| fallback_cwd.trim().to_owned());
    let command = non_empty(args.get("CommandLine"))
        .or_else(|| non_empty(args.get("command")))
        .unwrap_or_default();
    let transcript_path = non_empty(obj.get("transcriptPath")).or_else(|| non_empty(obj.get("transcript_path")));
    Some(ParsedCall {
        session_id,
        cwd,
        tool_name,
        command,
        args,
        transcript_path,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoAnswer {
    Unasked,
    Late,
    Expired,
    Stopped,
}

pub fn no_answer_reason(why: NoAnswer) -> &'static str {
    match why {
        NoAnswer::Unasked => {
            "Not run: too many commands were waiting for approval on the Fuyu island, so nobody could be asked about this one in time. Wait until the earlier ones are answered, then try again."
        }
        NoAnswer::Late => {
            "Not run: nobody answered on the Fuyu island in time. Tell the user it is waiting for their approval before trying again."
        }
        NoAnswer::Expired => {
            "Not run: the time to answer on the Fuyu island ran out. Tell the user it is waiting for their approval before trying again."
        }
        NoAnswer::Stopped => {
            "Not run: approval on the Fuyu island stopped or restarted before anyone answered. Try again, and tell the user if it happens again."
        }
    }
}

pub fn no_answer_denies(why: NoAnswer, mode: Mode) -> Option<&'static str> {
    if mode == Mode::Turbo || (mode == Mode::Triage && why == NoAnswer::Late) {
        None
    } else {
        Some(no_answer_reason(why))
    }
}
