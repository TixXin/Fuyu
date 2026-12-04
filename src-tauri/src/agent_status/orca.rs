use crate::system::CommandExt;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime},
};

use serde_json::Value;

use super::title::tab_shows_title;

use crate::system::CREATE_NO_WINDOW;

pub(super) const AGENT_TERMINALS_DIR_NAME: &str = "agent-terminals";
pub(super) const CHATS_DIR_NAME: &str = "agent-orca-chats";
pub(super) const ORCA_APP: &str = "orca";
const TERMINAL_HANDLE_VARIABLE: &str = "ORCA_TERMINAL_HANDLE";
const CHAT_VARIABLE: &str = "ORCA_AGENT_SESSION_ID";
const SESSION_ID_FIELDS: [&str; 3] = ["session_id", "conversationId", "sessionId"];
const LIST_TIMEOUT: Duration = Duration::from_secs(6);
const RECORD_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub(super) fn is_terminal_handle(handle: &str) -> bool {
    handle
        .strip_prefix("term_")
        .is_some_and(|id| (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
}

pub(super) fn is_chat_id(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub(super) fn record_session_id(record: &str) -> Option<String> {
    let input: Value = serde_json::from_str(record.trim_start_matches('\u{feff}')).ok()?;
    SESSION_ID_FIELDS
        .iter()
        .find_map(|field| input[*field].as_str().filter(|id| !id.is_empty()))
        .map(str::to_string)
}

pub(super) fn terminal_handle_for(app_dir: &Path, session_id: &str) -> Option<String> {
    newest_record_for(&app_dir.join(AGENT_TERMINALS_DIR_NAME), session_id, is_terminal_handle)
}

pub(super) fn chat_for(app_dir: &Path, session_id: &str) -> Option<String> {
    newest_record_for(&app_dir.join(CHATS_DIR_NAME), session_id, is_chat_id)
}

fn newest_record_for(dir: &Path, session_id: &str, accepts: fn(&str) -> bool) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    let now = SystemTime::now();
    let mut best: Option<(SystemTime, String)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(handle) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".json"))
            .filter(|handle| accepts(handle))
        else {
            continue;
        };
        let modified = entry.metadata().and_then(|metadata| metadata.modified()).unwrap_or(now);
        if now.duration_since(modified).is_ok_and(|age| age > RECORD_MAX_AGE) {
            if super::may_change_hook_files() {
                let _ = fs::remove_file(&path);
            }
            continue;
        }
        let matches = fs::read_to_string(&path)
            .ok()
            .and_then(|record| record_session_id(&record))
            .is_some_and(|id| id == session_id);
        if matches && best.as_ref().is_none_or(|(newest, _)| modified > *newest) {
            best = Some((modified, handle.to_string()));
        }
    }
    best.map(|(_, handle)| handle)
}

pub(super) fn terminal_handle_of_process(process_id: u32) -> Option<String> {
    crate::platform::process_env::environment_variable(process_id, TERMINAL_HANDLE_VARIABLE)
        .filter(|handle| is_terminal_handle(handle))
}

pub(super) fn chat_of_process(process_id: u32) -> Option<String> {
    crate::platform::process_env::environment_variable(process_id, CHAT_VARIABLE).filter(|id| is_chat_id(id))
}

pub(super) fn bot_of_folder(cwd: &str) -> Option<String> {
    let parts: Vec<&str> = cwd.trim_end_matches(['/', '\\']).split(['/', '\\']).collect();
    match parts.as_slice() {
        [.., orca, bots, name] if *orca == ".orca" && *bots == "bots" && is_chat_id(name) => Some(name.to_string()),
        _ => None,
    }
}

fn same_folder(a: &str, b: &str) -> bool {
    let normalize = |path: &str| path.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    !a.is_empty() && normalize(a) == normalize(b)
}

pub(super) fn only_agent_terminal(list_json: &str, agent: &str, cwd: &str) -> Option<String> {
    let list: Value = serde_json::from_str(list_json).ok()?;
    let mut matches = list["result"]["terminals"]
        .as_array()?
        .iter()
        .filter(|terminal| terminal["agentIdentity"] == agent && terminal["orphaned"] != true)
        .filter(|terminal| terminal["worktreePath"].as_str().is_some_and(|path| same_folder(path, cwd)))
        .filter_map(|terminal| terminal["handle"].as_str().filter(|handle| is_terminal_handle(handle)));
    let first = matches.next()?;
    matches.next().is_none().then(|| first.to_string())
}

pub(super) fn agent_terminal_titled(list_json: &str, agent: &str, title: &str) -> Option<String> {
    let list: Value = serde_json::from_str(list_json).ok()?;
    let mut matches = list["result"]["terminals"]
        .as_array()?
        .iter()
        .filter(|terminal| terminal["agentIdentity"] == agent && terminal["orphaned"] != true)
        .filter(|terminal| {
            terminal["title"].as_str().is_some_and(|tab| tab_shows_title(tab, title))
        })
        .filter_map(|terminal| terminal["handle"].as_str().filter(|handle| is_terminal_handle(handle)));
    let first = matches.next()?;
    matches.next().is_none().then(|| first.to_string())
}

pub(super) fn list_terminals(orca_exe: &Path) -> Option<String> {
    let cli = cli_path(orca_exe);
    if !cli.is_file() {
        return None;
    }
    let mut child = Command::new(cli)
        .args(["terminal", "list", "--json"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < LIST_TIMEOUT => thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader.join().ok()
}

pub(super) fn cli_path(orca_exe: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        mac_cli_path(orca_exe)
    } else {
        windows_cli_path(orca_exe)
    }
}

pub(super) fn windows_cli_path(orca_exe: &Path) -> PathBuf {
    orca_exe
        .parent()
        .unwrap_or(Path::new(""))
        .join("resources")
        .join("bin")
        .join("orca.exe")
}

pub(super) fn mac_cli_path(orca_exe: &Path) -> PathBuf {
    orca_exe
        .ancestors()
        .filter(|dir| dir.extension().is_some_and(|extension| extension == "app"))
        .last()
        .map(|bundle| bundle.join("Contents").join("Resources").join("bin").join("orca"))
        .unwrap_or_default()
}

pub(super) fn switch_terminal(orca_exe: &Path, handle: &str) -> bool {
    is_terminal_handle(handle) && run_cli(orca_exe, &["terminal", "switch", "--terminal", handle])
}

pub(super) fn open_bot_chat(orca_exe: &Path, bot: &str, chat: &str) -> bool {
    is_chat_id(bot) && is_chat_id(chat) && run_cli(orca_exe, &["bot", "chats", "open", chat, "--bot", bot, "--focus"])
}

fn run_cli(orca_exe: &Path, args: &[&str]) -> bool {
    let cli = cli_path(orca_exe);
    if !cli.is_file() {
        return false;
    }
    Command::new(cli)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(test)]
#[path = "orca_tests.rs"]
mod tests;
