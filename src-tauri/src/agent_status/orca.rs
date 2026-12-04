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
const WORKTREE_OPTION_PREFIX: &str = "worktree-list-option-";
const PROJECT_OPTION_PREFIX: &str = "worktree-list-option-project";
const SESSION_ID_FIELDS: [&str; 3] = ["session_id", "conversationId", "sessionId"];
const LIST_TIMEOUT: Duration = Duration::from_secs(6);
const RECORD_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChatPlace {
    pub(super) session_id: String,
    pub(super) worktree_id: String,
    pub(super) title: String,
    pub(super) repo: Option<String>,
}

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

pub(super) fn agent_name_for_provider(provider: &str) -> Option<&'static str> {
    match provider {
        "claudeCode" => Some("claude"),
        "codex" => Some("codex"),
        "antigravity" => Some("antigravity"),
        _ => None,
    }
}

pub(super) fn is_activatable_worktree_id(worktree_id: &str) -> bool {
    !worktree_id.is_empty()
        && !worktree_id.starts_with("folder:")
        && !worktree_id.chars().any(|c| c.is_control())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub(super) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[index + 1]), hex_value(bytes[index + 2])) {
                out.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn worktree_dom_id_matches(dom_id: &str, worktree_id: &str) -> bool {
    if worktree_id.is_empty() || !dom_id.starts_with(WORKTREE_OPTION_PREFIX) {
        return false;
    }
    let decoded = percent_decode(dom_id);
    let Some((_, tail)) = decoded.rsplit_once('|') else {
        return false;
    };
    if tail == worktree_id {
        return true;
    }
    match (tail.split_once("::"), worktree_id.split_once("::")) {
        (Some((repo_a, path_a)), Some((repo_b, path_b))) => repo_a == repo_b && same_folder(path_a, path_b),
        _ => false,
    }
}

pub(super) fn project_dom_id_matches(dom_id: &str, title: &str, repo: &str) -> bool {
    if repo.is_empty() || !dom_id.starts_with(PROJECT_OPTION_PREFIX) {
        return false;
    }
    let decoded = percent_decode(dom_id);
    if decoded.contains('|') {
        return false;
    }
    let repo_lower = repo.to_ascii_lowercase();
    if decoded.to_ascii_lowercase().ends_with(&format!("/{repo_lower}")) {
        return true;
    }
    let trimmed = title.trim();
    trimmed.len() >= repo.len()
        && trimmed.is_char_boundary(repo.len())
        && trimmed[..repo.len()].eq_ignore_ascii_case(repo)
        && trimmed[repo.len()..].chars().next().is_none_or(char::is_whitespace)
}

pub(super) fn tab_title_matches_exact(texts: &[String], target: &str) -> bool {
    let target = target.trim();
    !target.is_empty() && texts.iter().any(|text| text.trim() == target)
}

pub(super) fn tab_title_matches_fuzzy(texts: &[String], target: &str) -> bool {
    !target.trim().is_empty() && texts.iter().any(|text| tab_shows_title(text, target))
}

fn worktree_path(worktree_id: &str) -> Option<&str> {
    worktree_id
        .split_once("::")
        .map(|(_, path)| path)
        .filter(|path| !path.is_empty())
}

fn chat_place_from_value(value: &Value, fallback_session_id: Option<&str>) -> Option<ChatPlace> {
    if value["kind"].as_str() != Some("chat") {
        return None;
    }
    if value["hostId"].as_str().is_some_and(|host| host != "local") {
        return None;
    }
    let session_id = value["orcaSessionId"]
        .as_str()
        .or(fallback_session_id)
        .filter(|id| is_chat_id(id))?;
    let worktree_id = value["worktreeId"].as_str().filter(|id| !id.is_empty())?;
    let title = value["title"].as_str().filter(|title| !title.trim().is_empty())?;
    let repo = value["repo"]
        .as_str()
        .filter(|repo| !repo.is_empty())
        .map(str::to_string);
    Some(ChatPlace {
        session_id: session_id.to_string(),
        worktree_id: worktree_id.to_string(),
        title: title.to_string(),
        repo,
    })
}

pub(super) fn parse_chat_place(show_json: &str) -> Option<ChatPlace> {
    let payload: Value = serde_json::from_str(show_json).ok()?;
    if payload["ok"] != true {
        return None;
    }
    let fallback_id = payload["result"]["orcaSessionId"].as_str();
    payload["result"]["places"]
        .as_array()?
        .iter()
        .find_map(|place| chat_place_from_value(place, fallback_id))
}

fn only_match(mut iter: impl Iterator<Item = ChatPlace>) -> Option<ChatPlace> {
    let first = iter.next()?;
    iter.next().is_none().then_some(first)
}

pub(super) fn find_chat_in_list(
    list_json: &str,
    agent: &str,
    cwd: Option<&str>,
    title: Option<&str>,
) -> Option<ChatPlace> {
    let payload: Value = serde_json::from_str(list_json).ok()?;
    if payload["ok"] != true {
        return None;
    }
    let candidates: Vec<ChatPlace> = payload["result"]["agents"]
        .as_array()?
        .iter()
        .filter(|entry| entry["agent"].as_str() == Some(agent))
        .filter_map(|entry| chat_place_from_value(entry, None))
        .collect();
    if let Some(cwd) = cwd.filter(|cwd| !cwd.is_empty()) {
        let in_folder: Vec<ChatPlace> = candidates
            .iter()
            .filter(|place| worktree_path(&place.worktree_id).is_some_and(|path| same_folder(path, cwd)))
            .cloned()
            .collect();
        if let Some(title) = title.filter(|title| !title.trim().is_empty()) {
            if let Some(found) = only_match(
                in_folder
                    .iter()
                    .filter(|place| tab_shows_title(&place.title, title))
                    .cloned(),
            ) {
                return Some(found);
            }
        }
        if in_folder.len() == 1 {
            return in_folder.into_iter().next();
        }
    }
    if let Some(title) = title.filter(|title| !title.trim().is_empty()) {
        return only_match(
            candidates
                .into_iter()
                .filter(|place| tab_shows_title(&place.title, title)),
        );
    }
    None
}

pub(super) fn list_terminals(orca_exe: &Path) -> Option<String> {
    run_cli_output(orca_exe, &["terminal", "list", "--json"])
}

pub(super) fn list_agents(orca_exe: &Path) -> Option<String> {
    run_cli_output(orca_exe, &["agent", "list", "--json"])
}

pub(super) fn chat_place(orca_exe: &Path, chat_id: &str) -> Option<ChatPlace> {
    if !is_chat_id(chat_id) {
        return None;
    }
    let selector = format!("orca_session_id:{chat_id}");
    let json = run_cli_output(orca_exe, &["agent", "show", &selector, "--json"])?;
    parse_chat_place(&json)
}

pub(super) fn activate_worktree(orca_exe: &Path, worktree_id: &str) -> bool {
    if !is_activatable_worktree_id(worktree_id) {
        return false;
    }
    let selector = format!("id:{worktree_id}");
    let Some(json) = run_cli_output(orca_exe, &["worktree", "activate", "--worktree", &selector, "--json"]) else {
        return false;
    };
    serde_json::from_str::<Value>(&json)
        .ok()
        .is_some_and(|payload| payload["ok"] == true)
}

fn run_cli_output(orca_exe: &Path, args: &[&str]) -> Option<String> {
    let cli = cli_path(orca_exe);
    if !cli.is_file() {
        return None;
    }
    let mut child = Command::new(cli)
        .args(args)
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
