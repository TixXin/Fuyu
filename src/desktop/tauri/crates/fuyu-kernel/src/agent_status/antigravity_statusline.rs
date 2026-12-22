use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use serde_json::{json, Map, Value};

use super::{claude_hooks::read_json_config, write_text_file};

#[cfg(windows)]
pub const SCRIPT_FILE_NAME: &str = "fuyu-antigravity-statusline.ps1";
#[cfg(not(windows))]
pub const SCRIPT_FILE_NAME: &str = "fuyu-antigravity-statusline.sh";
#[cfg(windows)]
const SCRIPT: &str = include_str!("hooks/fuyu-antigravity-statusline.ps1");
#[cfg(not(windows))]
const SCRIPT: &str = include_str!("hooks/fuyu-antigravity-statusline.sh");

pub const NEXT_FILE_NAME: &str = "antigravity-statusline-next.txt";
pub const SNAPSHOT_FILE_NAME: &str = "antigravity-statusline.json";
pub const INSTALLED_FILE_NAME: &str = "antigravity-statusline-installed";
const MAX_SNAPSHOT_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatuslineContext {
    pub session_id: String,
    pub window_size: u64,
    pub current_tokens: Option<u64>,
}

fn cli_dir(gemini_dir: &Path) -> PathBuf {
    gemini_dir.join("antigravity-cli")
}

pub fn settings_path(gemini_dir: &Path) -> PathBuf {
    cli_dir(gemini_dir).join("settings.json")
}

fn cli_installed(gemini_dir: &Path) -> bool {
    cli_dir(gemini_dir).is_dir()
}

pub fn install(gemini_dir: &Path, app_dir: &Path) -> Result<(), String> {
    if !cli_installed(gemini_dir) {
        return Ok(());
    }
    let path = settings_path(gemini_dir);
    let mut config = read_json_config(&path, "Antigravity CLI settings.json")?;
    let Some(root) = config.as_object_mut() else {
        return Err("Antigravity CLI settings.json must contain a JSON object.".to_string());
    };
    write_script(app_dir)?;
    write_text_file(&app_dir.join(INSTALLED_FILE_NAME), "1")?;
    let ours = command(&app_dir.join(SCRIPT_FILE_NAME));
    let current = root.get("statusLine").cloned();
    let previous = current.as_ref().and_then(|line| line["command"].as_str()).map(str::to_string);
    let next_path = app_dir.join(NEXT_FILE_NAME);
    match previous.as_deref() {
        Some(previous) if is_ours(previous) => {}
        Some(previous) => {
            write_text_file(&next_path, previous)?;
            let _ = fuyu_base::private_files::tighten(&next_path);
        }
        None => {
            if next_path.exists() {
                fs::remove_file(&next_path).map_err(|error| format!("Failed to remove {}: {error}", next_path.display()))?;
            }
        }
    }
    let mut line = match current {
        Some(Value::Object(line)) => line,
        _ => Map::new(),
    };
    let had_previous = previous.as_deref().is_some_and(|prev| !is_ours(prev));
    if !had_previous && !next_path.exists() {
        line.entry("stack_with_default".to_string()).or_insert_with(|| json!(true));
    }
    if line.get("command").and_then(Value::as_str) == Some(ours.as_str())
        && line.get("type").and_then(Value::as_str) == Some("command")
        && root.get("statusLine").is_some_and(|existing| existing == &Value::Object(line.clone()))
    {
        return Ok(());
    }
    line.insert("type".into(), json!("command"));
    line.insert("command".into(), json!(ours));
    root.insert("statusLine".into(), Value::Object(line));
    write_settings(&path, &config)
}

pub fn uninstall(gemini_dir: &Path, app_dir: &Path) -> Result<(), String> {
    let next_path = app_dir.join(NEXT_FILE_NAME);
    let next = fs::read_to_string(&next_path).ok().map(|text| text.trim().to_string()).filter(|text| !text.is_empty());
    let path = settings_path(gemini_dir);
    if let Ok(text) = fs::read_to_string(&path) {
        let mut config = parse(&text)?;
        if let Some(root) = config.as_object_mut() {
            let ours = root.get("statusLine").and_then(|line| line["command"].as_str()).is_some_and(is_ours);
            if ours {
                match &next {
                    Some(next) => {
                        if let Some(Value::Object(line)) = root.get_mut("statusLine") {
                            line.insert("command".into(), json!(next));
                        }
                    }
                    None => {
                        root.remove("statusLine");
                    }
                }
                write_settings(&path, &config)?;
            }
        }
    }
    for file in [next_path, app_dir.join(INSTALLED_FILE_NAME), app_dir.join(SNAPSHOT_FILE_NAME)] {
        if file.exists() {
            fs::remove_file(&file).map_err(|error| format!("Failed to remove {}: {error}", file.display()))?;
        }
    }
    Ok(())
}

pub fn never_installed(gemini_dir: &Path, app_dir: &Path) -> bool {
    if !cli_installed(gemini_dir) || app_dir.join(INSTALLED_FILE_NAME).exists() {
        return false;
    }
    !in_use(gemini_dir)
}

pub fn script_outdated(gemini_dir: &Path, app_dir: &Path) -> bool {
    let installed = fs::read_to_string(app_dir.join(SCRIPT_FILE_NAME)).ok();
    in_use(gemini_dir) && super::hooks_state::script_outdated(installed.as_deref(), SCRIPT, true)
}

fn in_use(gemini_dir: &Path) -> bool {
    fs::read_to_string(settings_path(gemini_dir))
        .ok()
        .and_then(|text| parse(&text).ok())
        .and_then(|config| config["statusLine"]["command"].as_str().map(is_ours))
        .unwrap_or(false)
}

pub fn is_ours(command: &str) -> bool {
    command.contains("fuyu-antigravity-statusline")
}

pub fn read_context_snapshot(app_dir: &Path) -> Option<StatuslineContext> {
    let file = fs::File::open(app_dir.join(SNAPSHOT_FILE_NAME)).ok()?;
    let mut text = String::new();
    file.take(MAX_SNAPSHOT_BYTES).read_to_string(&mut text).ok()?;
    parse_context_snapshot(&text)
}

pub fn parse_context_snapshot(text: &str) -> Option<StatuslineContext> {
    let input = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()?;
    let session_id = input["conversation_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .or_else(|| input["session_id"].as_str().filter(|id| !id.is_empty()))?;
    let window = &input["context_window"];
    let window_size = window["context_window_size"].as_u64().filter(|size| *size > 0)?;
    let usage = &window["current_usage"];
    let total: u64 = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]
        .iter()
        .filter_map(|key| usage[*key].as_u64())
        .sum();
    Some(StatuslineContext {
        session_id: session_id.to_string(),
        window_size,
        current_tokens: (total > 0).then_some(total),
    })
}

fn parse(text: &str) -> Result<Value, String> {
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("Failed to parse Antigravity CLI settings.json: {error}"))
}

fn write_settings(path: &Path, config: &Value) -> Result<(), String> {
    let json = serde_json::to_string_pretty(config)
        .map_err(|error| format!("Failed to serialize Antigravity CLI settings.json: {error}"))?;
    write_text_file(path, &json)
}

#[cfg(windows)]
fn write_script(app_dir: &Path) -> Result<(), String> {
    write_text_file(&app_dir.join(SCRIPT_FILE_NAME), &super::normalize_windows_line_endings(SCRIPT))
}

#[cfg(not(windows))]
fn write_script(app_dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let path = app_dir.join(SCRIPT_FILE_NAME);
    write_text_file(&path, &SCRIPT.replace("\r\n", "\n"))?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
        .map_err(|error| format!("Failed to make {} runnable: {error}", path.display()))
}

fn command(script: &Path) -> String {
    super::claude_hooks::claude_code_powershell_command(script, &[])
}

#[cfg(test)]
#[path = "antigravity_statusline_tests.rs"]
mod tests;
