use std::sync::Arc;

use fuyu_libs_edits::json as json_edits;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Edit, Kind, Lasts, Put, Stat, State, Step};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::{ReadText, TurnPace, read_text_bounded};
use crate::services::{Fs, Timer};

pub const SERVER_NAME: &str = "fuyu";
pub const SERVER_KEY: &str = "mcpServers";
pub const BACKUP_SUFFIX: &str = "fuyu-backup";
pub const CODEX_BLOCK_BEGIN: &str = "# BEGIN Fuyu MCP";
pub const CODEX_BLOCK_END: &str = "# END Fuyu MCP";
pub const CODEX_TOOL_TIMEOUT_SECS: u64 = 630;
pub const MAX_MCP_FILE_BYTES: u64 = 512 * 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum McpClient {
    ClaudeCode,
    Codex,
    Cursor,
}

pub const ALL_CLIENTS: [McpClient; 3] = [McpClient::ClaudeCode, McpClient::Codex, McpClient::Cursor];

impl McpClient {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
        }
    }

    pub fn config_path(self, home: &str) -> String {
        let base = home.replace('\\', "/").trim_end_matches('/').to_owned();
        match self {
            Self::ClaudeCode => format!("{base}/.claude.json"),
            Self::Codex => format!("{base}/.codex/config.toml"),
            Self::Cursor => format!("{base}/.cursor/mcp.json"),
        }
    }

    pub fn probe_dir(self, home: &str) -> String {
        let base = home.replace('\\', "/").trim_end_matches('/').to_owned();
        match self {
            Self::ClaudeCode => format!("{base}/.claude"),
            Self::Codex => format!("{base}/.codex"),
            Self::Cursor => format!("{base}/.cursor"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum McpState {
    Missing,
    Installed,
    Other,
    Broken,
    TooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpServer {
    pub command: String,
    pub args: Vec<String>,
}

impl McpServer {
    pub fn for_program(program_path: &str, config_path: Option<&str>, dev_lane: bool) -> Option<Self> {
        let cleaned = program_path.trim();
        if cleaned.is_empty() {
            return None;
        }
        let mut args = vec!["mcp".to_owned()];
        if dev_lane
            && let Some(cfg) = config_path.filter(|cfg| !cfg.is_empty())
        {
            args.push("--config".to_owned());
            args.push(cfg.to_owned());
        }
        Some(Self {
            command: cleaned.to_owned(),
            args,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpClientStatus {
    pub client: McpClient,
    pub config_path: String,
    pub detected: bool,
    pub state: McpState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpSetup {
    pub command: Option<String>,
    pub clients: Vec<McpClientStatus>,
}

fn backup_path(path: &str) -> String {
    format!("{path}.{BACKUP_SUFFIX}")
}

fn json_entry(client: McpClient, server: &McpServer) -> Value {
    match client {
        McpClient::ClaudeCode => json!({
            "type": "stdio",
            "command": server.command,
            "args": server.args,
            "env": {},
        }),
        McpClient::Cursor | McpClient::Codex => json!({
            "command": server.command,
            "args": server.args,
        }),
    }
}

pub fn inspect_json_text(text: &str, server: Option<&McpServer>) -> McpState {
    let Ok(root) = json_edits::read(text) else {
        return McpState::Broken;
    };
    let Some(obj) = root.as_object() else {
        return McpState::Broken;
    };
    let Some(servers_val) = obj.get(SERVER_KEY) else {
        return McpState::Missing;
    };
    let Some(servers) = servers_val.as_object() else {
        return McpState::Broken;
    };
    let Some(entry) = servers.get(SERVER_NAME) else {
        return McpState::Missing;
    };
    match server {
        Some(srv)
            if entry.get("command").and_then(Value::as_str) == Some(srv.command.as_str())
                && entry.get("args") == Some(&json!(srv.args)) =>
        {
            McpState::Installed
        }
        _ => McpState::Other,
    }
}

pub fn rewrite_json_install(client: McpClient, original: &str, server: &McpServer) -> Result<String, String> {
    if inspect_json_text(original, Some(server)) == McpState::Broken {
        return Err("Existing JSON configuration is damaged; Fuyu left it untouched.".into());
    }
    let entry = json_entry(client, server);
    json_edits::set(original, &[SERVER_KEY, SERVER_NAME], &entry).map_err(|err| err.to_string())
}

pub fn rewrite_json_uninstall(original: &str) -> Result<String, String> {
    match inspect_json_text(original, None) {
        McpState::Broken => return Err("Existing JSON configuration is damaged; Fuyu left it untouched.".into()),
        McpState::Missing => return Ok(original.to_owned()),
        McpState::Installed | McpState::Other | McpState::TooLarge => {}
    }
    let removed = json_edits::remove(original, &[SERVER_KEY, SERVER_NAME]).map_err(|err| err.to_string())?;
    let trimmed = removed.trim_start_matches('\u{feff}').trim();
    if trimmed == "{}" {
        Ok(String::new())
    } else {
        Ok(removed)
    }
}

fn toml_basic_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned())
}

pub fn codex_block(server: &McpServer) -> String {
    let args: Vec<String> = server.args.iter().map(|arg| toml_basic_string(arg)).collect();
    format!(
        "{CODEX_BLOCK_BEGIN}\n[mcp_servers.{SERVER_NAME}]\ncommand = {}\nargs = [{}]\ntool_timeout_sec = {CODEX_TOOL_TIMEOUT_SECS}\n{CODEX_BLOCK_END}\n",
        toml_basic_string(&server.command),
        args.join(", ")
    )
}

fn newline_of(content: &str) -> &'static str {
    if content.contains("\r\n") { "\r\n" } else { "\n" }
}

fn begins_other_fuyu_block(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed != CODEX_BLOCK_BEGIN
        && (trimmed.starts_with("# BEGIN Fuyu ") || trimmed.starts_with("# BEGIN FocuSD "))
}

fn is_fuyu_table(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') || trimmed.starts_with("[[") || !trimmed.ends_with(']') {
        return false;
    }
    let key: String = trimmed
        .trim_start_matches('[')
        .trim_end_matches(']')
        .chars()
        .filter(|ch| !matches!(ch, '"' | '\'' | ' ' | '\t'))
        .collect();
    let own = format!("mcp_servers.{SERVER_NAME}");
    key == own || key.starts_with(&format!("{own}."))
}

fn is_damaged_codex_toml(content: &str) -> bool {
    if content.contains('\0') {
        return true;
    }
    let mut in_table = false;
    let mut open_block = false;
    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed == CODEX_BLOCK_BEGIN {
            if open_block {
                return true;
            }
            open_block = true;
            continue;
        }
        if trimmed == CODEX_BLOCK_END {
            if !open_block {
                return true;
            }
            open_block = false;
            continue;
        }
        if begins_other_fuyu_block(trimmed) {
            open_block = false;
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') {
            let without_comment = trimmed.split('#').next().unwrap_or(trimmed).trim_end();
            if !without_comment.ends_with(']') {
                return true;
            }
            in_table = true;
            continue;
        }
        if !in_table
            && let Some((lhs, _)) = trimmed.split_once('=')
            && lhs.trim() == "mcp_servers"
        {
            return true;
        }
    }
    false
}

fn trailing_comments(lines: &[&str]) -> usize {
    let is_loose = |line: &&str| line.trim().is_empty() || line.trim_start().starts_with('#');
    let loose = lines.len() - lines.iter().rev().take_while(|line| is_loose(line)).count();
    lines[loose..]
        .iter()
        .position(|line| line.trim_start().starts_with('#'))
        .map_or(lines.len(), |at| loose + at)
}

fn tables_of_others(text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let starts: Vec<usize> = (0..lines.len())
        .filter(|&at| lines[at].trim_start().starts_with('['))
        .collect();
    let mut kept = lines[..starts.first().copied().unwrap_or(lines.len())].concat();
    for (at, &start) in starts.iter().enumerate() {
        let end = starts.get(at + 1).copied().unwrap_or(lines.len());
        let table = &lines[start..end];
        let ours = is_fuyu_table(table[0].trim());
        kept.push_str(&table[if ours { trailing_comments(table) } else { 0 }..].concat());
    }
    kept
}

fn after_newline(text: &str) -> Option<&str> {
    text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n'))
}

fn before_newline(text: &str) -> Option<&str> {
    text.strip_suffix("\r\n").or_else(|| text.strip_suffix('\n'))
}

fn at_line_start(text: &str) -> bool {
    text.is_empty() || text.ends_with('\n')
}

fn push_kept(next: &mut String, block: &str, kept: &str) {
    let kept = kept.trim_start_matches(['\r', '\n']);
    let newline = newline_of(block);
    let spaced = next.is_empty() || next.ends_with("\n\n") || next.ends_with("\n\r\n");
    if !spaced && block.lines().next().is_some_and(|line| line.trim().is_empty()) {
        next.push_str(newline);
    }
    next.push_str(kept.trim_end());
    next.push_str(newline);
}

fn without_gap(next: &mut String, tail: &str, rest: &str) -> bool {
    let remaining = format!("{tail}{rest}");
    let before = before_newline(next)
        .filter(|before| at_line_start(before) || remaining.is_empty() || after_newline(&remaining).is_some())
        .map(str::len);
    if let Some(length) = before {
        next.truncate(length);
    }
    if at_line_start(next) && after_newline(&remaining) == Some("") {
        return true;
    }
    next.push_str(tail);
    false
}

fn remove_codex_blocks(content: &str) -> String {
    let mut next = String::new();
    let mut block: Option<String> = None;
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        offset += line.len();
        let mark = line.trim();
        let Some(inside) = block.as_mut() else {
            if mark == CODEX_BLOCK_BEGIN {
                block = Some(String::new());
            } else if mark != CODEX_BLOCK_END {
                next.push_str(line);
            }
            continue;
        };
        if mark != CODEX_BLOCK_END && !begins_other_fuyu_block(mark) {
            inside.push_str(line);
            continue;
        }
        let inside = std::mem::take(inside);
        let kept = tables_of_others(&inside);
        block = (mark == CODEX_BLOCK_BEGIN).then(String::new);
        if !kept.trim().is_empty() {
            push_kept(&mut next, &inside, &kept);
        } else {
            let rest = if mark == CODEX_BLOCK_END {
                &content[offset..]
            } else {
                &content[offset - line.len()..]
            };
            if without_gap(&mut next, "", rest) {
                return next;
            }
        }
        if mark != CODEX_BLOCK_BEGIN && mark != CODEX_BLOCK_END {
            next.push_str(line);
        }
    }
    if let Some(rest) = block {
        let kept = tables_of_others(&rest);
        if kept.trim().is_empty() {
            without_gap(&mut next, "", "");
        } else {
            push_kept(&mut next, &rest, &kept);
        }
    }
    next
}

pub fn uninstalled_codex(content: &str) -> Result<String, String> {
    if is_damaged_codex_toml(content) {
        return Err("Existing Codex config.toml is damaged; Fuyu left it untouched.".into());
    }
    Ok(tables_of_others(&remove_codex_blocks(content)))
}

pub fn installed_codex(content: &str, server: &McpServer) -> Result<String, String> {
    let cleaned = uninstalled_codex(content)?;
    let newline = newline_of(content);
    let gap = if cleaned.is_empty() {
        ""
    } else if cleaned.ends_with('\n') {
        newline
    } else {
        match newline {
            "\r\n" => "\r\n\r\n",
            _ => "\n\n",
        }
    };
    let block = codex_block(server).replace('\n', newline);
    Ok(format!("{cleaned}{gap}{block}"))
}

pub fn inspect_codex_text(content: &str, server: Option<&McpServer>) -> McpState {
    if is_damaged_codex_toml(content) {
        return McpState::Broken;
    }
    let normalized = content.replace("\r\n", "\n");
    if server.is_some_and(|srv| normalized.contains(&codex_block(srv))) {
        return McpState::Installed;
    }
    if normalized.contains(CODEX_BLOCK_BEGIN) || normalized.lines().any(is_fuyu_table) {
        McpState::Other
    } else {
        McpState::Missing
    }
}

pub async fn inspect_all(
    fs: &dyn Fs,
    timer: Option<Arc<dyn Timer>>,
    home: Option<&str>,
    server: Option<&McpServer>,
) -> McpSetup {
    let Some(home) = home.filter(|dir| !dir.trim().is_empty()) else {
        return McpSetup {
            command: server.map(|srv| srv.command.clone()),
            clients: Vec::new(),
        };
    };
    let mut pace = TurnPace::new(timer);
    let mut clients = Vec::with_capacity(ALL_CLIENTS.len());
    for client in ALL_CLIENTS {
        let config_path = client.config_path(home);
        let probe_dir = client.probe_dir(home);
        let stats = fs
            .stat(
                Caller::default(),
                Stat {
                    paths: vec![config_path.clone(), probe_dir],
                },
            )
            .await
            .unwrap_or_default();
        let file_present = stats.first().is_some_and(|st| st.state == State::Present && st.kind != Some(Kind::Dir));
        let dir_present = stats.get(1).is_some_and(|st| st.state == State::Present);
        let detected = file_present || dir_present;
        let state = match read_text_bounded(fs, &config_path, MAX_MCP_FILE_BYTES, &mut pace).await {
            Ok(ReadText::Missing) => McpState::Missing,
            Ok(ReadText::TooLarge(_)) => McpState::TooLarge,
            Ok(ReadText::Content(text)) => match client {
                McpClient::Codex => inspect_codex_text(&text, server),
                McpClient::ClaudeCode | McpClient::Cursor => inspect_json_text(&text, server),
            },
            Err(_) => McpState::Broken,
        };
        clients.push(McpClientStatus {
            client,
            config_path,
            detected,
            state,
        });
    }
    McpSetup {
        command: server.map(|srv| srv.command.clone()),
        clients,
    }
}

pub async fn install_client(
    fs: &dyn Fs,
    timer: Option<Arc<dyn Timer>>,
    home: &str,
    client: McpClient,
    server: &McpServer,
) -> Result<(), String> {
    let path = client.config_path(home);
    let mut pace = TurnPace::new(timer);
    let (had_file, original) = match read_text_bounded(fs, &path, MAX_MCP_FILE_BYTES, &mut pace).await? {
        ReadText::Missing => (false, String::new()),
        ReadText::TooLarge(size) => {
            return Err(format!("{path} is {size} bytes (over 512 KB); Fuyu left it untouched."));
        }
        ReadText::Content(text) => (true, text),
    };
    let (next, undo) = match client {
        McpClient::Codex => (
            installed_codex(&original, server)?,
            vec![Step::CutBlock {
                begin: CODEX_BLOCK_BEGIN.into(),
                end: CODEX_BLOCK_END.into(),
            }],
        ),
        McpClient::ClaudeCode | McpClient::Cursor => (
            rewrite_json_install(client, &original, server)?,
            vec![Step::PutKey {
                at: vec![SERVER_KEY.into(), SERVER_NAME.into()],
            }],
        ),
    };
    if had_file && next == original {
        return Ok(());
    }
    if had_file {
        fs.write(
            Caller::default(),
            Put {
                path: backup_path(&path),
                content: Content::Text(original.clone()),
            },
        )
        .await
        .map_err(|failure| format!("Could not back up {path}: {}", failure.message))?;
    }
    fs.edit(
        Caller::default(),
        Edit {
            path,
            content: next,
            undo,
            lasts: Lasts::UntilOff,
            from: Some(original),
        },
    )
    .await
    .map_err(|failure| failure.message)
}

pub async fn uninstall_client(
    fs: &dyn Fs,
    timer: Option<Arc<dyn Timer>>,
    home: &str,
    client: McpClient,
) -> Result<(), String> {
    let path = client.config_path(home);
    let mut pace = TurnPace::new(timer.clone());
    let original = match read_text_bounded(fs, &path, MAX_MCP_FILE_BYTES, &mut pace).await? {
        ReadText::Missing => return Ok(()),
        ReadText::TooLarge(size) => {
            return Err(format!("{path} is {size} bytes (over 512 KB); Fuyu left it untouched."));
        }
        ReadText::Content(text) => text,
    };
    let current_state = match client {
        McpClient::Codex => inspect_codex_text(&original, None),
        McpClient::ClaudeCode | McpClient::Cursor => inspect_json_text(&original, None),
    };
    match current_state {
        McpState::Missing => return Ok(()),
        McpState::Broken | McpState::TooLarge => {
            return Err(format!("{path} is damaged; Fuyu left it untouched."));
        }
        McpState::Installed | McpState::Other => {}
    }
    let next = match client {
        McpClient::Codex => uninstalled_codex(&original)?,
        McpClient::ClaudeCode | McpClient::Cursor => rewrite_json_uninstall(&original)?,
    };
    if !next.is_empty() {
        fs.write(
            Caller::default(),
            Put {
                path: backup_path(&path),
                content: Content::Text(original.clone()),
            },
        )
        .await
        .map_err(|failure| format!("Could not back up {path}: {}", failure.message))?;
    }
    let undone = fs
        .undo(Caller::default(), At { path: path.clone() })
        .await
        .unwrap_or(false);
    if undone {
        let mut verify_pace = TurnPace::new(timer);
        let after = match read_text_bounded(fs, &path, MAX_MCP_FILE_BYTES, &mut verify_pace).await {
            Ok(ReadText::Missing) => McpState::Missing,
            Ok(ReadText::Content(text)) => match client {
                McpClient::Codex => inspect_codex_text(&text, None),
                McpClient::ClaudeCode | McpClient::Cursor => inspect_json_text(&text, None),
            },
            _ => McpState::Other,
        };
        if after == McpState::Missing {
            return Ok(());
        }
    }
    if next == original {
        return Ok(());
    }
    let undo = match client {
        McpClient::Codex => vec![Step::CutBlock {
            begin: CODEX_BLOCK_BEGIN.into(),
            end: CODEX_BLOCK_END.into(),
        }],
        McpClient::ClaudeCode | McpClient::Cursor => vec![Step::PutKey {
            at: vec![SERVER_KEY.into(), SERVER_NAME.into()],
        }],
    };
    fs.edit(
        Caller::default(),
        Edit {
            path,
            content: next,
            undo,
            lasts: Lasts::UntilOff,
            from: Some(original),
        },
    )
    .await
    .map_err(|failure| failure.message)
}
