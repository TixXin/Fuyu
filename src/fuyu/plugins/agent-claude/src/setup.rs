use fuyu_libs_agents::hookfile::Plan;
use serde_json::{Value, json};

const NOTIFICATIONS: &str = "permission_prompt|elicitation_dialog|agent_needs_input";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Commands {
    pub status: String,
    pub approval: String,
    pub ask: String,
    pub bash: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Status,
    Approval,
    Ask,
}

const WANTED: [(&str, Option<&str>, Line, bool); 15] = [
    ("SessionStart", None, Line::Status, true),
    ("SessionEnd", None, Line::Status, false),
    ("UserPromptSubmit", None, Line::Status, false),
    ("PreToolUse", Some("*"), Line::Status, false),
    ("PreToolUse", Some("AskUserQuestion"), Line::Ask, false),
    ("PermissionRequest", None, Line::Approval, false),
    ("PostToolUse", None, Line::Status, true),
    ("PostToolUseFailure", None, Line::Status, true),
    ("PermissionDenied", None, Line::Status, true),
    ("Notification", Some(NOTIFICATIONS), Line::Status, false),
    ("PreCompact", None, Line::Status, false),
    ("PostCompact", None, Line::Status, false),
    ("Stop", None, Line::Status, false),
    ("StopFailure", None, Line::Status, false),
    ("SubagentStop", None, Line::Status, true),
];

pub const HOOKS: usize = WANTED.len();

fn entry(commands: &Commands, matcher: Option<&str>, line: Line, background: bool) -> Value {
    let (command, timeout) = match line {
        Line::Status => (&commands.status, 10),
        Line::Approval => (&commands.approval, 150),
        Line::Ask => (&commands.ask, 150),
    };
    let mut hook = json!({ "type": "command", "command": command, "timeout": timeout });
    if commands.bash {
        hook["shell"] = json!("bash");
    }
    if background {
        hook["async"] = json!(true);
    }
    let mut entry = json!({ "hooks": [hook] });
    if let Some(matcher) = matcher {
        entry["matcher"] = json!(matcher);
    }
    entry
}

pub fn plan(program: &str, commands: &Commands) -> Plan {
    let wanted = WANTED.iter();
    Plan {
        nested: true,
        program: program.to_owned(),
        agent: "claudeCode",
        channels: &["status", "approval", "ask"],
        commands: vec![commands.status.clone(), commands.approval.clone(), commands.ask.clone()],
        wanted: wanted.map(|&(event, matcher, line, background)| (event, entry(commands, matcher, line, background))).collect(),
        ..Plan::default()
    }
}
