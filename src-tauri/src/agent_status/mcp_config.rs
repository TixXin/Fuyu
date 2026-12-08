use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::AppHandle;

use super::{
    claude_code,
    codex_hooks::{remove_hook_blocks, toml_basic_string},
    codex_usage::codex_home,
    write_text_file,
};

pub(super) const SERVER_NAME: &str = "fuyu";
const BACKUP_SUFFIX: &str = "fuyu-backup";
const CODEX_BLOCK_BEGIN: &str = "# BEGIN Fuyu MCP";
const CODEX_BLOCK_END: &str = "# END Fuyu MCP";
const SERVER_KEY: &str = "mcpServers";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum McpClient {
    ClaudeCode,
    Codex,
    Cursor,
}

const CLIENTS: [McpClient; 3] = [McpClient::ClaudeCode, McpClient::Codex, McpClient::Cursor];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum McpState {
    Missing,
    Installed,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct McpServer {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientState {
    client: McpClient,
    config_path: String,
    detected: bool,
    state: McpState,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSetup {
    command: Option<String>,
    clients: Vec<McpClientState>,
}

pub(super) fn config_path(client: McpClient, home: &Path) -> PathBuf {
    match client {
        McpClient::ClaudeCode => match super::config_dirs::override_for(claude_code::PROVIDER)
            .or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).filter(|dir| dir.is_absolute()))
        {
            Some(dir) => dir.join(".claude.json"),
            None => home.join(".claude.json"),
        },
        McpClient::Codex => codex_home(home).join("config.toml"),
        McpClient::Cursor => super::cursor::home(home).join("mcp.json"),
    }
}

fn detected(client: McpClient, home: &Path, path: &Path) -> bool {
    path.is_file()
        || match client {
            McpClient::ClaudeCode => claude_code::config_dir(home).is_dir(),
            McpClient::Codex => codex_home(home).is_dir(),
            McpClient::Cursor => super::cursor::home(home).is_dir(),
        }
}

pub(super) fn cli_in(exe_dir: &Path) -> Option<PathBuf> {
    let candidates = if cfg!(windows) {
        vec![exe_dir.join("bin").join("fuyu.exe"), exe_dir.join("fuyu-cli.exe")]
    } else {
        vec![exe_dir.join("fuyu-cli")]
    };
    candidates.into_iter().find(|path| path.is_file())
}

fn backup(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let target = path.with_file_name(format!("{name}.{BACKUP_SUFFIX}"));
    fs::copy(path, &target).map(|_| ()).map_err(|error| format!("Could not back up {} before changing it: {error}", path.display()))
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Could not read {}: {error}", path.display())),
    }
}

fn json_entry(client: McpClient, server: &McpServer) -> Value {
    match client {
        McpClient::ClaudeCode => json!({ "type": "stdio", "command": server.command, "args": server.args, "env": {} }),
        _ => json!({ "command": server.command, "args": server.args }),
    }
}

fn parse_json(path: &Path, text: &str) -> Result<Value, String> {
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Ok(json!({}));
    }
    let value: Value = serde_json::from_str(trimmed).map_err(|error| format!("{} is not valid JSON ({error}); fix it first, the island does not change it", path.display()))?;
    if value.is_object() {
        Ok(value)
    } else {
        Err(format!("{} does not hold a JSON object; the island does not change it", path.display()))
    }
}

fn servers_mut<'a>(root: &'a mut Value, path: &Path) -> Result<&'a mut Map<String, Value>, String> {
    let Some(root) = root.as_object_mut() else { return Err(format!("{} does not hold a JSON object", path.display())) };
    let servers = root.entry(SERVER_KEY).or_insert_with(|| Value::Object(Map::new()));
    servers.as_object_mut().ok_or_else(|| format!("\"{SERVER_KEY}\" in {} is not an object; the island does not change it", path.display()))
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    backup(path)?;
    write_text_file(path, &format!("{text}\n"))
}

fn install_json(client: McpClient, path: &Path, server: &McpServer) -> Result<(), String> {
    let text = read_optional(path)?;
    let mut root = parse_json(path, text.as_deref().unwrap_or_default())?;
    let entry = json_entry(client, server);
    let servers = servers_mut(&mut root, path)?;
    if text.is_some() && servers.get(SERVER_NAME) == Some(&entry) {
        return Ok(());
    }
    servers.insert(SERVER_NAME.to_string(), entry);
    write_json(path, &root)
}

fn uninstall_json(path: &Path) -> Result<(), String> {
    let Some(text) = read_optional(path)? else { return Ok(()) };
    let mut root = parse_json(path, &text)?;
    let removed = root.get_mut(SERVER_KEY).and_then(Value::as_object_mut).and_then(|servers| servers.remove(SERVER_NAME));
    if removed.is_none() {
        return Ok(());
    }
    write_json(path, &root)
}

fn state_json(path: &Path, server: Option<&McpServer>) -> McpState {
    let entry = read_optional(path)
        .ok()
        .flatten()
        .and_then(|text| parse_json(path, &text).ok())
        .and_then(|root| root.get(SERVER_KEY)?.get(SERVER_NAME).cloned());
    match (entry, server) {
        (None, _) => McpState::Missing,
        (Some(entry), Some(server))
            if entry.get("command").and_then(Value::as_str) == Some(server.command.as_str()) && entry.get("args") == Some(&json!(server.args)) =>
        {
            McpState::Installed
        }
        (Some(_), _) => McpState::Other,
    }
}

const CODEX_TOOL_TIMEOUT_SECS: u64 = 630;

pub(super) fn codex_block(server: &McpServer) -> String {
    let args: Vec<String> = server.args.iter().map(|arg| toml_basic_string(arg)).collect();
    format!(
        "{CODEX_BLOCK_BEGIN}\n[mcp_servers.{SERVER_NAME}]\ncommand = {}\nargs = [{}]\ntool_timeout_sec = {CODEX_TOOL_TIMEOUT_SECS}\n{CODEX_BLOCK_END}\n",
        toml_basic_string(&server.command),
        args.join(", ")
    )
}

fn is_fuyu_table(line: &str) -> bool {
    let line = line.trim();
    if !line.starts_with('[') || line.starts_with("[[") {
        return false;
    }
    let key: String = line.trim_start_matches('[').trim_end_matches(']').chars().filter(|character| !matches!(character, '"' | '\'' | ' ' | '\t')).collect();
    let own = format!("mcp_servers.{SERVER_NAME}");
    key == own || key.starts_with(&format!("{own}."))
}

fn strip_codex(content: &str) -> String {
    let managed = remove_hook_blocks(content, CODEX_BLOCK_BEGIN, CODEX_BLOCK_END);
    let mut kept = Vec::new();
    let mut skipping = false;
    for line in managed.split_inclusive('\n') {
        if line.trim_start().starts_with('[') {
            skipping = is_fuyu_table(line);
        }
        if !skipping {
            kept.push(line);
        }
    }
    kept.concat()
}

fn with_newlines(text: &str, crlf: bool) -> String {
    if crlf {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text.to_string()
    }
}

pub(super) fn installed_codex(content: &str, server: &McpServer) -> String {
    let crlf = content.contains("\r\n");
    let rest = strip_codex(content);
    let rest = rest.trim_end();
    let joined = if rest.is_empty() { codex_block(server) } else { format!("{rest}\n\n{}", codex_block(server)) };
    with_newlines(&joined, crlf)
}

pub(super) fn uninstalled_codex(content: &str) -> String {
    let crlf = content.contains("\r\n");
    let rest = strip_codex(content);
    let rest = rest.trim_end();
    if rest.is_empty() {
        String::new()
    } else {
        with_newlines(&format!("{rest}\n"), crlf)
    }
}

fn install_codex(path: &Path, server: &McpServer) -> Result<(), String> {
    let content = read_optional(path)?;
    let next = installed_codex(content.as_deref().unwrap_or_default(), server);
    if content.as_deref() == Some(next.as_str()) {
        return Ok(());
    }
    backup(path)?;
    write_text_file(path, &next)
}

fn uninstall_codex(path: &Path) -> Result<(), String> {
    let Some(content) = read_optional(path)? else { return Ok(()) };
    if strip_codex(&content) == content {
        return Ok(());
    }
    backup(path)?;
    write_text_file(path, &uninstalled_codex(&content))
}

pub(super) fn state_codex(content: &str, server: Option<&McpServer>) -> McpState {
    let normalized = content.replace("\r\n", "\n");
    if server.is_some_and(|server| normalized.contains(&codex_block(server))) {
        return McpState::Installed;
    }
    if normalized.contains(CODEX_BLOCK_BEGIN) || normalized.lines().any(is_fuyu_table) {
        McpState::Other
    } else {
        McpState::Missing
    }
}

pub(super) fn install(client: McpClient, path: &Path, server: &McpServer) -> Result<(), String> {
    match client {
        McpClient::Codex => install_codex(path, server),
        _ => install_json(client, path, server),
    }
}

pub(super) fn uninstall(client: McpClient, path: &Path) -> Result<(), String> {
    match client {
        McpClient::Codex => uninstall_codex(path),
        _ => uninstall_json(path),
    }
}

pub(super) fn state(client: McpClient, path: &Path, server: Option<&McpServer>) -> McpState {
    match client {
        McpClient::Codex => read_optional(path).ok().flatten().map_or(McpState::Missing, |content| state_codex(&content, server)),
        _ => state_json(path, server),
    }
}

fn server_for(app: &AppHandle) -> Option<McpServer> {
    let exe = std::env::current_exe().ok()?;
    let command = cli_in(exe.parent()?)?;
    let mut args = vec!["mcp".to_string()];
    if crate::dev_lane::lane().is_some() {
        if let Ok(home) = crate::home_dir::fuyu_home(tauri::Manager::path(app)) {
            args.push("--config".to_string());
            args.push(home.join("local-api.json").display().to_string());
        }
    }
    Some(McpServer { command: command.display().to_string(), args })
}

fn setup(app: &AppHandle) -> Result<McpSetup, String> {
    let home = crate::system::windows_home_dir()?;
    let server = server_for(app);
    let clients = CLIENTS
        .iter()
        .map(|&client| {
            let path = config_path(client, &home);
            McpClientState { client, detected: detected(client, &home, &path), state: state(client, &path, server.as_ref()), config_path: path.display().to_string() }
        })
        .collect();
    Ok(McpSetup { command: server.map(|server| server.command), clients })
}

#[tauri::command]
pub async fn get_mcp_setup(app: AppHandle) -> Result<McpSetup, String> {
    setup(&app)
}

#[tauri::command]
pub async fn install_mcp_client(app: AppHandle, client: McpClient) -> Result<McpSetup, String> {
    let server = server_for(&app).ok_or_else(|| "This copy of Fuyu has no fuyu command next to it, so there is nothing for the MCP settings to start. Install Fuyu with its installer.".to_string())?;
    let home = crate::system::windows_home_dir()?;
    install(client, &config_path(client, &home), &server)?;
    setup(&app)
}

#[tauri::command]
pub async fn uninstall_mcp_client(app: AppHandle, client: McpClient) -> Result<McpSetup, String> {
    let home = crate::system::windows_home_dir()?;
    uninstall(client, &config_path(client, &home))?;
    setup(&app)
}

pub(super) fn uninstall_everywhere(home: &Path) -> Vec<String> {
    CLIENTS.iter().filter_map(|&client| uninstall(client, &config_path(client, home)).err()).collect()
}

#[cfg(test)]
#[path = "mcp_config_tests.rs"]
mod tests;
