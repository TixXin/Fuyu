use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

use super::antigravity::{gemini_dir, lives_here, PROVIDER, QUESTION_TOOL};
use super::antigravity_statusline;
use super::codex_hooks::{agent_running_command_with, agent_status_command};
use super::harness::HookEnv;
use super::hooks_state::HookInstallState;
use super::uninstall::remove_file_if_exists;
use super::write_text_file;

pub const NAME: &str = "fuyu";
const MANIFEST_FILE: &str = "plugin.json";
const HOOKS_FILE: &str = "hooks.json";
const RULES_DIR: &str = "rules";
const RULES_FILE: &str = "AGENTS.md";

pub fn dir(gemini: &Path) -> PathBuf {
    gemini.join("config").join("plugins").join(NAME)
}

fn hooks_path(gemini: &Path) -> PathBuf {
    dir(gemini).join(HOOKS_FILE)
}

pub fn rules_path(gemini: &Path) -> PathBuf {
    dir(gemini).join(RULES_DIR).join(RULES_FILE)
}

pub fn is_rules_path(path: &Path) -> bool {
    let mut parts = path.components().rev().map(|part| part.as_os_str());
    [RULES_FILE, RULES_DIR, NAME, "plugins"].iter().all(|expected| parts.next().is_some_and(|part| part == *expected))
}

pub fn legacy_hooks_path(gemini: &Path) -> PathBuf {
    gemini.join("config").join(HOOKS_FILE)
}

pub fn manifest_text() -> String {
    let manifest = json!({
        "name": NAME,
        "displayName": "Fuyu",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "Shows Antigravity sessions on the Fuyu island and adds its reply status marker. Fuyu manages this plugin: change it from Settings → AI Agent in Fuyu.",
        "author": { "name": "Fuyu", "url": "https://fuyu.tix.xin" },
        "homepage": "https://fuyu.tix.xin",
    });
    format!("{}\n", serde_json::to_string_pretty(&manifest).unwrap_or_default())
}

pub fn turned_off(gemini: &Path) -> bool {
    read_json(&gemini.join("config").join("config.json")).is_some_and(|config| config["plugins"][NAME]["enabled"] == Value::Bool(false))
}

fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn prepare(gemini: &Path) -> Result<(), String> {
    let dir = dir(gemini);
    let rules = dir.join(RULES_DIR);
    fs::create_dir_all(&rules).map_err(|error| format!("Failed to create {}: {error}", rules.display()))?;
    let manifest = dir.join(MANIFEST_FILE);
    let text = manifest_text();
    if fs::read_to_string(&manifest).ok().as_deref() == Some(text.as_str()) {
        return Ok(());
    }
    write_text_file(&manifest, &text)
}

pub fn prune(gemini: &Path) -> Result<(), String> {
    let dir = dir(gemini);
    if !dir.is_dir() {
        return Ok(());
    }
    let rules = rules_path(gemini);
    if fs::read_to_string(&rules).is_ok_and(|text| !text.trim().is_empty()) {
        return Ok(());
    }
    remove_file_if_exists(&rules)?;
    let _ = fs::remove_dir(dir.join(RULES_DIR));
    if hooks_path(gemini).exists() {
        return Ok(());
    }
    remove_file_if_exists(&dir.join(MANIFEST_FILE))?;
    let _ = fs::remove_dir(&dir);
    Ok(())
}

pub fn hook_group(env: &HookEnv) -> Value {
    let handler = |command: String, timeout: i64| json!({ "type": "command", "command": command, "timeout": timeout });
    let running = |phase: &str| handler(agent_running_command_with(env.running_script, PROVIDER, phase), 5);
    json!({
        "enabled": true,
        "SessionStart": [running("start")],
        "PreInvocation": [running("running")],
        "PreToolUse": [{ "matcher": QUESTION_TOOL, "hooks": [running("ask")] }],
        "PostToolUse": [{ "matcher": QUESTION_TOOL, "hooks": [running("answered")] }],
        "Stop": [running("stop"), handler(agent_status_command(env.status_script, PROVIDER, "completed"), 10)],
    })
}

fn legacy_group(gemini: &Path) -> Option<Value> {
    read_json(&legacy_hooks_path(gemini)).map(|config| config[NAME].clone()).filter(|group| !group.is_null())
}

pub fn hooks_state(env: &HookEnv) -> HookInstallState {
    if !lives_here(env.home_dir) {
        return HookInstallState::Absent;
    }
    let gemini = gemini_dir(env.home_dir);
    if turned_off(&gemini) {
        return HookInstallState::Disabled;
    }
    let installed = read_json(&hooks_path(&gemini)).map(|config| config[NAME].clone()).filter(|group| !group.is_null());
    let state = match (installed, legacy_group(&gemini)) {
        (Some(group), None) if group == hook_group(env) => HookInstallState::Current,
        (None, None) => HookInstallState::NotInstalled,
        _ => HookInstallState::Outdated,
    };
    match (state, env.running_script.parent()) {
        (HookInstallState::Current, Some(app_dir))
            if antigravity_statusline::never_installed(&gemini, app_dir)
                || antigravity_statusline::script_outdated(&gemini, app_dir) =>
        {
            HookInstallState::Outdated
        }
        _ => state,
    }
}

pub fn install_hooks(env: &HookEnv) -> Result<(), String> {
    if !lives_here(env.home_dir) {
        return Ok(());
    }
    let gemini = gemini_dir(env.home_dir);
    prepare(&gemini)?;
    let content = serde_json::to_string_pretty(&json!({ NAME: hook_group(env) }))
        .map_err(|error| format!("Failed to serialize the Antigravity plugin hooks: {error}"))?;
    write_text_file(&hooks_path(&gemini), &format!("{content}\n"))?;
    remove_legacy_group(&gemini)?;
    match env.running_script.parent() {
        Some(app_dir) => antigravity_statusline::install(&gemini, app_dir),
        None => Ok(()),
    }
}

pub fn uninstall_hooks(env: &HookEnv) -> Result<(), String> {
    let gemini = gemini_dir(env.home_dir);
    if let Some(app_dir) = env.running_script.parent() {
        antigravity_statusline::uninstall(&gemini, app_dir)?;
    }
    remove_file_if_exists(&hooks_path(&gemini))?;
    prune(&gemini)?;
    remove_legacy_group(&gemini)
}

fn remove_legacy_group(gemini: &Path) -> Result<(), String> {
    let path = legacy_hooks_path(gemini);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Failed to read Antigravity hooks.json: {error}")),
    };
    let trimmed = content.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let mut config: Value =
        serde_json::from_str(trimmed).map_err(|error| format!("Failed to parse Antigravity hooks.json: {error}"))?;
    let root = config.as_object_mut().ok_or_else(|| "Antigravity hooks.json must contain a JSON object.".to_string())?;
    if root.remove(NAME).is_none() {
        return Ok(());
    }
    let serialized =
        serde_json::to_string_pretty(&config).map_err(|error| format!("Failed to serialize Antigravity hooks.json: {error}"))?;
    write_text_file(&path, &serialized)
}

#[cfg(test)]
#[path = "antigravity_plugin_tests.rs"]
mod tests;
