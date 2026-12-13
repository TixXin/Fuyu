use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde_json::Value;

const TAIL_MAX_BYTES: u64 = 256 * 1024;
const DROID_APPROVED_TOOLS: &str = "^(Bash|Execute|RunCommand|Edit|Write|MultiEdit)$";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    PermissionRequest,
    PreToolUse(&'static str),
    Behavior,
    None,
}

struct Home {
    dir: &'static str,
    env: &'static str,
}

struct CompatSpec {
    provider: &'static str,
    homes: &'static [Home],
    reply: Reply,
    aliases: &'static [(&'static str, &'static str)],
}

const SPECS: [CompatSpec; 6] = [
    CompatSpec {
        provider: "qoder",
        homes: &[
            Home { dir: ".qoder", env: "QODER_CONFIG_DIR" },
            Home { dir: ".qoder-cn", env: "QODERCN_CONFIG_DIR" },
        ],
        reply: Reply::PermissionRequest,
        aliases: &[],
    },
    CompatSpec {
        provider: "codebuddy",
        homes: &[Home { dir: ".codebuddy", env: "CODEBUDDY_CONFIG_DIR" }],
        reply: Reply::PermissionRequest,
        aliases: &[],
    },
    CompatSpec {
        provider: "qwen",
        homes: &[Home { dir: ".qwen", env: "QWEN_HOME" }],
        reply: Reply::PermissionRequest,
        aliases: &[],
    },
    CompatSpec {
        provider: "grok",
        homes: &[Home { dir: ".grok", env: "GROK_HOME" }],
        reply: Reply::None,
        aliases: &[
            ("sessionId", "session_id"),
            ("toolName", "tool_name"),
            ("toolInput", "tool_input"),
            ("notificationType", "notification_type"),
        ],
    },
    CompatSpec {
        provider: "copilot",
        homes: &[Home { dir: ".copilot", env: "COPILOT_HOME" }],
        reply: Reply::Behavior,
        aliases: &[
            ("sessionId", "session_id"),
            ("toolName", "tool_name"),
            ("toolArgs", "tool_input"),
        ],
    },
    CompatSpec {
        provider: "droid",
        homes: &[Home { dir: ".factory", env: "FACTORY_HOME" }],
        reply: Reply::PreToolUse(DROID_APPROVED_TOOLS),
        aliases: &[],
    },
];

pub type ClaimedFn = fn(&[u8], Option<&Path>) -> Option<&'static str>;
pub type CodexReviewerFn = fn(&str, Option<&Path>) -> bool;

static STATUS_BRIDGE: OnceLock<(ClaimedFn, CodexReviewerFn)> = OnceLock::new();

pub fn set_status_bridge(claimed: ClaimedFn, codex_reviewer: CodexReviewerFn) {
    let _ = STATUS_BRIDGE.set((claimed, codex_reviewer));
}

fn spec(provider: &str) -> Option<&'static CompatSpec> {
    SPECS.iter().find(|spec| spec.provider == provider)
}

pub fn compat_reply(provider: &str) -> Option<Reply> {
    spec(provider).map(|spec| spec.reply)
}

pub fn compat_input(provider: &str, input: &mut Value) {
    let Some(spec) = spec(provider) else {
        return;
    };
    let Some(fields) = input.as_object_mut() else {
        return;
    };
    for (from, to) in spec.aliases {
        if fields.get(*to).is_none_or(Value::is_null) {
            if let Some(value) = fields.get(*from).cloned() {
                fields.insert((*to).to_string(), value);
            }
        }
    }
}

pub fn claimed_elsewhere(body: &[u8], home_dir: Option<&Path>) -> Option<&'static str> {
    if let Some((claimed, _)) = STATUS_BRIDGE.get() {
        return claimed(body, home_dir);
    }
    let input: Value = serde_json::from_slice(body).ok()?;
    SPECS.iter().find(|spec| default_claims(spec, &input, home_dir)).map(|spec| spec.provider)
}

fn default_claims(spec: &CompatSpec, input: &Value, home_dir: Option<&Path>) -> bool {
    let transcript = input["transcript_path"].as_str().filter(|path| !path.is_empty()).map(Path::new);
    spec.aliases.iter().any(|(from, _)| input.get(*from).is_some())
        || transcript.zip(home_dir).is_some_and(|(path, home)| {
            spec.homes.iter().any(|item| {
                let dir = env::var_os(item.env)
                    .map(PathBuf::from)
                    .filter(|dir| dir.is_absolute())
                    .unwrap_or_else(|| home.join(item.dir));
                path.starts_with(dir)
            })
        })
}

pub fn codex_reviews_its_own_approvals(session_id: &str, rollout: Option<&Path>) -> bool {
    if let Some((_, reviewer)) = STATUS_BRIDGE.get() {
        return reviewer(session_id, rollout);
    }
    let Some(path) = rollout else {
        return false;
    };
    let Some(tail) = read_tail(path) else {
        return false;
    };
    let mode = tail
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|record| record["type"] == "turn_context")
        .and_then(|record| codex_permission_mode(&record["payload"]));
    matches!(mode, Some("auto" | "bypass"))
}

fn codex_permission_mode(payload: &Value) -> Option<&'static str> {
    let approval = payload["approval_policy"].as_str()?;
    let full_access = payload["sandbox_policy"]["type"] == "danger-full-access";
    let reviews_itself = approval == "never" || payload["approvals_reviewer"] == "auto_review";
    Some(match (reviews_itself, full_access) {
        (true, true) => "bypass",
        (true, false) => "auto",
        (false, _) => "default",
    })
}

fn read_tail(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len > TAIL_MAX_BYTES {
        file.seek(SeekFrom::Start(len - TAIL_MAX_BYTES)).ok()?;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if len > TAIL_MAX_BYTES {
        Some(text.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or(text))
    } else {
        Some(text)
    }
}

#[cfg(not(windows))]
pub fn user_home_dir() -> Result<PathBuf, String> {
    env::var("HOME")
        .ok()
        .map(|home| home.trim().to_string())
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "Failed to resolve the user home directory.".to_string())
}

#[cfg(windows)]
pub fn user_home_dir() -> Result<PathBuf, String> {
    if let Ok(user_profile) = env::var("USERPROFILE") {
        let user_profile = user_profile.trim();
        if !user_profile.is_empty() {
            return Ok(PathBuf::from(user_profile));
        }
    }
    match (env::var("HOMEDRIVE"), env::var("HOMEPATH")) {
        (Ok(home_drive), Ok(home_path)) if !home_drive.is_empty() && !home_path.is_empty() => {
            Ok(PathBuf::from(format!("{home_drive}{home_path}")))
        }
        _ => Err("Failed to resolve the Windows user profile directory.".to_string()),
    }
}
