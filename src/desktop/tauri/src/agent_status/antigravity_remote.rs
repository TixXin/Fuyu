use serde_json::{json, Value};

use super::antigravity;
use super::antigravity_plugin;
use super::harness::{RemoteFiles, ScanRoots};
use super::remote_fetch::run_ssh;
use super::remote_hosts::SshTarget;
use super::remote_setup::edit;
use super::sessions::AgentSessionSummary;

const HOOKS_PATH: &str = ".gemini/config/hooks.json";
const CLI_DIR: &str = ".gemini/antigravity-cli";
const MIRRORED_APP_DIR: &str = ".fuyu";
const SAVED_DIR: &str = ".fuyu/agent-antigravity";
const HOOK_NAME: &str = antigravity_plugin::NAME;
const PLUGIN_DIR: &str = ".gemini/config/plugins/fuyu";

pub(super) const REMOTE_FILES: RemoteFiles = RemoteFiles {
    find: &[
        "for j in $(find .fuyu/agent-antigravity -maxdepth 1 -type f -name '*.json' -mmin -\"$W\" 2>/dev/null); do \
         echo \"$j\"; c=${j##*/}; c=${c#*-}; c=${c%.json}; \
         f=\".gemini/antigravity-cli/annotations/$c.pbtxt\"; [ -f \"$f\" ] && echo \"$f\"; \
         t=\".gemini/antigravity-cli/brain/$c/.system_generated/logs/transcript_full.jsonl\"; \
         [ -f \"$t\" ] || t=\".gemini/antigravity-cli/brain/$c/.system_generated/logs/transcript.jsonl\"; \
         [ -f \"$t\" ] && echo \"$t\"; done",
    ],
    session_dirs: &[".gemini/antigravity-cli/brain/"],
    files: &[],
    checkpoint_dirs: &[".fuyu/agent-antigravity/", ".gemini/antigravity-cli/annotations/"],
};

pub(super) fn read_sessions(roots: &ScanRoots, now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    match roots.local_app_dir {
        Some(app_dir) => antigravity::sessions_at(app_dir, Some(roots.home_dir), true, now, window_ms),
        None => antigravity::sessions_at(&roots.home_dir.join(MIRRORED_APP_DIR), Some(roots.home_dir), false, now, window_ms),
    }
}

fn save_command(state: &str, reply: &str) -> String {
    format!(
        "umask 077; d=\"$HOME/{SAVED_DIR}\"; t=\"$d/.$$-$(date +%s).tmp\"; mkdir -p \"$d\" && cat > \"$t\" && \
         c=$(sed -n 's/.*\"conversationId\" *: *\"\\([A-Za-z0-9_.-]*\\)\".*/\\1/p' \"$t\" | head -n 1) && [ -n \"$c\" ] && \
         rm -f \"$d/running-$c.json\" \"$d/ask-$c.json\" \"$d/stop-$c.json\" && mv -f \"$t\" \"$d/{state}-$c.json\"; rm -f \"$t\"; \
         find \"$d\" -maxdepth 1 -type f -mmin +1440 -delete 2>/dev/null; {reply}exit 0"
    )
}

fn hook_group() -> Value {
    let handler = |state: &str, reply: &str| json!({ "type": "command", "command": save_command(state, reply), "timeout": 5 });
    let save = |state: &str| json!([handler(state, "")]);
    let on_question = |state: &str| json!([{ "matcher": antigravity::QUESTION_TOOL, "hooks": [handler(state, "printf '{}\\n'; ")] }]);
    json!({
        "enabled": true,
        "SessionStart": save("running"),
        "PreInvocation": save("running"),
        "PreToolUse": on_question("ask"),
        "PostToolUse": on_question("running"),
        "Stop": save("stop"),
    })
}

pub(super) fn plugin_hooks() -> Result<String, String> {
    serde_json::to_string_pretty(&json!({ HOOK_NAME: hook_group() })).map_err(|error| error.to_string())
}

fn lives_there(target: &SshTarget) -> Result<bool, String> {
    let said = run_ssh(target, &format!("[ -d \"$HOME/{CLI_DIR}\" ] && echo yes; exit 0\n"))?;
    Ok(String::from_utf8_lossy(&said).trim() == "yes")
}

pub(super) fn prepare(target: &SshTarget) -> Result<(), String> {
    if !lives_there(target)? {
        return Ok(());
    }
    run_ssh(target, &format!("mkdir -p \"$HOME/{PLUGIN_DIR}/rules\"\n"))?;
    edit(target, &format!("{PLUGIN_DIR}/plugin.json"), &|_| Ok(antigravity_plugin::manifest_text()))
}

pub(super) fn install(target: &SshTarget) -> Result<(), String> {
    if !lives_there(target)? {
        return Ok(());
    }
    prepare(target)?;
    edit(target, &format!("{PLUGIN_DIR}/hooks.json"), &|_| plugin_hooks())?;
    edit(target, HOOKS_PATH, &without_remote_hooks)
}

pub(super) fn without_remote_hooks(text: &str) -> Result<String, String> {
    if text.trim().is_empty() {
        return Ok(text.to_string());
    }
    let mut config: Value =
        serde_json::from_str(text).map_err(|error| format!("Failed to parse ~/{HOOKS_PATH}: {error}"))?;
    let root = config
        .as_object_mut()
        .ok_or_else(|| format!("~/{HOOKS_PATH} must contain a JSON object"))?;
    if root.remove(HOOK_NAME).is_none() {
        return Ok(text.to_string());
    }
    serde_json::to_string_pretty(&config).map_err(|error| error.to_string())
}

pub(super) fn prune_script() -> String {
    format!(
        "d=\"$HOME/{PLUGIN_DIR}\"; [ -d \"$d\" ] || exit 0; r=\"$d/rules/AGENTS.md\"; \
         grep -q '[^[:space:]]' \"$r\" 2>/dev/null && exit 0; rm -f \"$r\"; rmdir \"$d/rules\" 2>/dev/null; \
         [ -e \"$d/hooks.json\" ] && exit 0; rm -f \"$d/plugin.json\"; rmdir \"$d\" 2>/dev/null; exit 0\n"
    )
}

pub(super) fn prune(target: &SshTarget) -> Result<(), String> {
    run_ssh(target, &prune_script()).map(|_| ())
}

pub(super) fn uninstall(target: &SshTarget) -> Result<(), String> {
    run_ssh(target, &format!("rm -f \"$HOME/{PLUGIN_DIR}/hooks.json\"\n"))?;
    prune(target)?;
    edit(target, HOOKS_PATH, &without_remote_hooks)
}

#[cfg(test)]
#[path = "antigravity_remote_tests.rs"]
mod tests;
