use crate::system::CommandExt;
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, PoisonError},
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
const SIDEBAR_TOGGLE_LABELS: [&str; 2] = ["Toggle Sidebar", "切换侧边栏"];
const LIST_TIMEOUT: Duration = Duration::from_secs(6);
const RECORD_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const CHAT_PLACE_CACHE_TTL: Duration = Duration::from_secs(30);
const MAX_CACHED_PLACES: usize = 64;
const MAX_CACHED_REPLIES: usize = 256;
const MIN_REPLY_MATCH_CHARS: usize = 12;

static CHAT_PLACE_CACHE: Mutex<Option<HashMap<String, (Instant, ChatPlace)>>> = Mutex::new(None);
static SESSION_REPLY_CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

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

pub(super) fn chat_records_map(app_dir: &Path) -> HashMap<String, String> {
    let dir = app_dir.join(CHATS_DIR_NAME);
    let Ok(entries) = fs::read_dir(&dir) else {
        return HashMap::new();
    };
    let now = SystemTime::now();
    let mut best: HashMap<String, (SystemTime, String)> = HashMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(chat_id) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".json"))
            .filter(|id| is_chat_id(id))
        else {
            continue;
        };
        let modified = entry.metadata().and_then(|metadata| metadata.modified()).unwrap_or(now);
        if now.duration_since(modified).is_ok_and(|age| age > RECORD_MAX_AGE) {
            continue;
        }
        let Some(session_id) = fs::read_to_string(&path)
            .ok()
            .and_then(|record| record_session_id(&record))
        else {
            continue;
        };
        if best.get(&session_id).is_none_or(|(newest, _)| modified > *newest) {
            best.insert(session_id, (modified, chat_id.to_string()));
        }
    }
    best.into_iter().map(|(session_id, (_, chat_id))| (session_id, chat_id)).collect()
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

pub(super) fn agent_names_for_provider(provider: &str) -> &'static [&'static str] {
    match provider {
        "claudeCode" => &["claude", "claude-agent-teams"],
        "codex" => &["codex"],
        "antigravity" => &["antigravity"],
        "dsh" => &["dsh"],
        "grok" => &["grok"],
        "opencode" => &["opencode"],
        "cursor" => &["cursor"],
        "droid" => &["droid"],
        "pi" => &["pi"],
        "copilot" => &["copilot"],
        "kimiCode" => &["kimi", "kimi-code"],
        "qwen" => &["qwen", "qwen-code"],
        "codebuddy" => &["codebuddy"],
        "qoder" => &["qoder"],
        _ => &[],
    }
}

pub(super) fn is_sidebar_toggle_label(label: &str) -> bool {
    let trimmed = label.trim();
    SIDEBAR_TOGGLE_LABELS
        .iter()
        .any(|known| trimmed.eq_ignore_ascii_case(known))
}

pub(super) fn cached_chat_place(chat_id: &str) -> Option<ChatPlace> {
    let mut guard = CHAT_PLACE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = guard.get_or_insert_with(HashMap::new);
    let (saved_at, place) = cache.get(chat_id)?;
    if saved_at.elapsed() <= CHAT_PLACE_CACHE_TTL {
        Some(place.clone())
    } else {
        cache.remove(chat_id);
        None
    }
}

pub(super) fn remember_chat_place(chat_id: &str, place: &ChatPlace) {
    if !is_chat_id(chat_id) {
        return;
    }
    let mut guard = CHAT_PLACE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = guard.get_or_insert_with(HashMap::new);
    cache.retain(|_, (saved_at, _)| saved_at.elapsed() <= CHAT_PLACE_CACHE_TTL);
    if cache.len() >= MAX_CACHED_PLACES {
        cache.clear();
    }
    cache.insert(chat_id.to_string(), (Instant::now(), place.clone()));
}

pub(super) fn forget_chat_place(chat_id: &str) {
    let mut guard = CHAT_PLACE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(cache) = guard.as_mut() {
        cache.remove(chat_id);
    }
}

pub(super) fn remember_session_replies<'a>(items: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) {
    let mut guard = SESSION_REPLY_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = guard.get_or_insert_with(HashMap::new);
    for (session_id, reply) in items {
        if let Some(text) = reply.map(str::trim).filter(|text| !text.is_empty()) {
            if cache.len() >= MAX_CACHED_REPLIES && !cache.contains_key(session_id) {
                cache.clear();
            }
            cache.insert(session_id.to_string(), text.to_string());
        }
    }
}

pub(super) fn session_reply(session_id: &str) -> Option<String> {
    let guard = SESSION_REPLY_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    guard.as_ref()?.get(session_id).cloned()
}

fn reply_fingerprint(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .take(64)
        .collect()
}

pub(super) fn reply_snippet_matches(orca_reply: &str, session_reply: &str) -> bool {
    let a = reply_fingerprint(orca_reply);
    let b = reply_fingerprint(session_reply);
    let min_len = a.chars().count().min(b.chars().count());
    if min_len < MIN_REPLY_MATCH_CHARS {
        return false;
    }
    let prefix_len = min_len.min(20);
    let a_prefix: String = a.chars().take(prefix_len).collect();
    let b_prefix: String = b.chars().take(prefix_len).collect();
    a_prefix == b_prefix || a.contains(&b_prefix) || b.contains(&a_prefix)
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
    agents: &[&str],
    cwd: Option<&str>,
    title: Option<&str>,
    last_message: Option<&str>,
) -> Option<ChatPlace> {
    if agents.is_empty() {
        return None;
    }
    let payload: Value = serde_json::from_str(list_json).ok()?;
    if payload["ok"] != true {
        return None;
    }
    let candidates: Vec<(ChatPlace, Option<String>)> = payload["result"]["agents"]
        .as_array()?
        .iter()
        .filter(|entry| entry["agent"].as_str().is_some_and(|agent| agents.contains(&agent)))
        .filter_map(|entry| {
            let place = chat_place_from_value(entry, None)?;
            let reply = entry["lastAssistantMessage"]
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .map(str::to_string);
            Some((place, reply))
        })
        .collect();
    let reply_hint = last_message.filter(|text| !text.trim().is_empty());
    let title_hint = title.filter(|text| !text.trim().is_empty());
    if let Some(cwd) = cwd.filter(|cwd| !cwd.is_empty()) {
        let in_folder: Vec<(ChatPlace, Option<String>)> = candidates
            .iter()
            .filter(|(place, _)| worktree_path(&place.worktree_id).is_some_and(|path| same_folder(path, cwd)))
            .cloned()
            .collect();
        if let Some(title) = title_hint {
            if let Some(found) = only_match(
                in_folder
                    .iter()
                    .filter(|(place, _)| tab_shows_title(&place.title, title))
                    .map(|(place, _)| place.clone()),
            ) {
                return Some(found);
            }
        }
        if let Some(reply) = reply_hint {
            if let Some(found) = only_match(
                in_folder
                    .iter()
                    .filter(|(_, orca_reply)| {
                        orca_reply
                            .as_deref()
                            .is_some_and(|text| reply_snippet_matches(text, reply))
                    })
                    .map(|(place, _)| place.clone()),
            ) {
                return Some(found);
            }
        }
        if in_folder.len() == 1 {
            return in_folder.into_iter().next().map(|(place, _)| place);
        }
    }
    if let Some(title) = title_hint {
        if let Some(found) = only_match(
            candidates
                .iter()
                .filter(|(place, _)| tab_shows_title(&place.title, title))
                .map(|(place, _)| place.clone()),
        ) {
            return Some(found);
        }
    }
    if let Some(reply) = reply_hint {
        return only_match(
            candidates
                .into_iter()
                .filter(|(_, orca_reply)| {
                    orca_reply
                        .as_deref()
                        .is_some_and(|text| reply_snippet_matches(text, reply))
                })
                .map(|(place, _)| place),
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
