use serde_json::Value;

use crate::matching::tab_shows_title;

pub const APP: &str = "orca";
const WORKTREE_OPTION: &str = "worktree-list-option-";
const PROJECT_OPTION: &str = "worktree-list-option-project";
const MIN_REPLY_CHARS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub id: String,
    pub worktree: String,
    pub title: String,
    pub repo: Option<String>,
}

pub fn is_terminal_handle(handle: &str) -> bool {
    handle
        .strip_prefix("term_")
        .is_some_and(|id| (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
}

pub fn is_chat_id(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn bot_of_folder(folder: &str) -> Option<String> {
    let parts: Vec<&str> = folder.trim_end_matches(['/', '\\']).split(['/', '\\']).collect();
    match parts.as_slice() {
        [.., orca, bots, name] if *orca == ".orca" && *bots == "bots" && is_chat_id(name) => Some((*name).to_string()),
        _ => None,
    }
}

pub fn cli_path(orca: &str, system: &str) -> String {
    let path = orca.replace('\\', "/");
    if system == "macos" {
        let end = path.split('/').scan(0, |from, part| {
            let end = *from + part.len();
            *from = end + 1;
            Some((part, end))
        });
        let bundle = end.into_iter().find(|(part, _)| part.ends_with(".app")).map(|(_, end)| &path[..end]);
        return bundle.map(|bundle| format!("{bundle}/Contents/Resources/bin/orca")).unwrap_or_default();
    }
    path.rsplit_once('/').map(|(folder, _)| format!("{folder}/resources/bin/orca.exe")).unwrap_or_default()
}

fn same_folder(a: &str, b: &str) -> bool {
    let plain = |path: &str| path.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    !a.is_empty() && plain(a) == plain(b)
}

fn terminals(list: &str) -> Vec<Value> {
    let parsed: Value = serde_json::from_str(list).unwrap_or(Value::Null);
    parsed["result"]["terminals"].as_array().cloned().unwrap_or_default()
}

fn only<T>(mut found: impl Iterator<Item = T>) -> Option<T> {
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn handles<'a>(list: &'a [Value], agent: &'a str, wanted: impl Fn(&Value) -> bool + 'a) -> Option<String> {
    let found = list
        .iter()
        .filter(|terminal| terminal["agentIdentity"] == agent && terminal["orphaned"] != true)
        .filter(|terminal| wanted(terminal))
        .filter_map(|terminal| terminal["handle"].as_str().filter(|handle| is_terminal_handle(handle)));
    only(found).map(str::to_string)
}

pub fn terminal_titled(list: &str, agent: &str, title: &str) -> Option<String> {
    handles(&terminals(list), agent, |one| one["title"].as_str().is_some_and(|tab| tab_shows_title(tab, title)))
}

pub fn terminal_in_pane(list: &str, pane: &str) -> Option<String> {
    let (tab, leaf) = pane.split_once(':')?;
    terminals(list)
        .iter()
        .find(|one| one["tabId"] == tab && one["leafId"] == leaf && one["orphaned"] != true)
        .and_then(|one| one["handle"].as_str())
        .filter(|handle| is_terminal_handle(handle))
        .map(str::to_string)
}

pub fn only_terminal_in(list: &str, agent: &str, folder: &str) -> Option<String> {
    handles(&terminals(list), agent, |one| one["worktreePath"].as_str().is_some_and(|path| same_folder(path, folder)))
}

pub fn agent_names(agent: &str) -> &'static [&'static str] {
    match agent {
        "claudeCode" => &["claude", "claude-agent-teams"],
        "codex" => &["codex"],
        "antigravity" => &["antigravity"],
        "dsh" => &["dsh"],
        "grok" => &["grok"],
        "opencode" => &["opencode", "opencode2"],
        "cursor" => &["cursor"],
        "droid" => &["droid"],
        "pi" => &["pi"],
        "copilot" => &["copilot"],
        "kimiCode" => &["kimi", "kimi-code"],
        "qwen" => &["qwen", "qwen-code"],
        "codebuddy" => &["codebuddy"],
        "qoder" => &["qoder", "qoder-cn"],
        "mimo" => &["mimo", "mimo-code"],
        "hermes" => &["hermes"],
        _ => &[],
    }
}

fn chat_of(value: &Value, fallback: Option<&str>) -> Option<Chat> {
    if value["kind"].as_str() != Some("chat") || value["hostId"].as_str().is_some_and(|host| host != "local") {
        return None;
    }
    let id = value["orcaSessionId"].as_str().or(fallback).filter(|id| is_chat_id(id))?;
    let worktree = value["worktreeId"].as_str().filter(|id| !id.is_empty())?;
    let title = value["title"].as_str().filter(|title| !title.trim().is_empty())?;
    let repo = value["repo"].as_str().filter(|repo| !repo.is_empty()).map(str::to_string);
    Some(Chat { id: id.to_string(), worktree: worktree.to_string(), title: title.to_string(), repo })
}

pub fn chat_shown(show: &str) -> Option<Chat> {
    let parsed: Value = serde_json::from_str(show).ok()?;
    if parsed["ok"] != true {
        return None;
    }
    let fallback = parsed["result"]["orcaSessionId"].as_str();
    parsed["result"]["places"].as_array()?.iter().find_map(|place| chat_of(place, fallback))
}

fn fingerprint(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).take(64).collect()
}

pub fn replies_match(one: &str, other: &str) -> bool {
    let (a, b) = (fingerprint(one), fingerprint(other));
    let shorter = a.chars().count().min(b.chars().count());
    if shorter < MIN_REPLY_CHARS {
        return false;
    }
    let taken = shorter.min(20);
    let a_start: String = a.chars().take(taken).collect();
    let b_start: String = b.chars().take(taken).collect();
    a_start == b_start || a.contains(&b_start) || b.contains(&a_start)
}

pub fn chat_in_list(list: &str, agents: &[&str], folder: &str, title: &str, reply: &str) -> Option<Chat> {
    let parsed: Value = serde_json::from_str(list).ok()?;
    if parsed["ok"] != true {
        return None;
    }
    let all: Vec<(Chat, String)> = parsed["result"]["agents"]
        .as_array()?
        .iter()
        .filter(|entry| entry["agent"].as_str().is_some_and(|agent| agents.contains(&agent)))
        .filter_map(|entry| {
            let said = entry["lastAssistantMessage"].as_str().unwrap_or_default().to_string();
            chat_of(entry, None).map(|chat| (chat, said))
        })
        .collect();
    let titled = |entry: &&(Chat, String)| !title.trim().is_empty() && tab_shows_title(&entry.0.title, title);
    let said = |entry: &&(Chat, String)| !reply.trim().is_empty() && replies_match(&entry.1, reply);
    let in_folder: Vec<(Chat, String)> = all
        .iter()
        .filter(|(chat, _)| chat.worktree.split_once("::").is_some_and(|(_, path)| same_folder(path, folder)))
        .cloned()
        .collect();
    only(in_folder.iter().filter(titled))
        .or_else(|| only(in_folder.iter().filter(said)))
        .or_else(|| only(in_folder.iter()))
        .or_else(|| only(all.iter().filter(titled)))
        .or_else(|| only(all.iter().filter(said)))
        .map(|(chat, _)| chat.clone())
}

pub fn can_activate(worktree: &str) -> bool {
    !worktree.is_empty() && !worktree.starts_with("folder:") && !worktree.chars().any(char::is_control)
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).and_then(|digit| u8::try_from(digit).ok())
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%'
            && at + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[at + 1]), hex(bytes[at + 2]))
        {
            out.push((high << 4) | low);
            at += 3;
            continue;
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn is_worktree_item(dom_id: &str, worktree: &str) -> bool {
    if worktree.is_empty() || !dom_id.starts_with(WORKTREE_OPTION) {
        return false;
    }
    let decoded = percent_decode(dom_id);
    let Some((_, tail)) = decoded.rsplit_once('|') else { return false };
    if tail == worktree {
        return true;
    }
    match (tail.split_once("::"), worktree.split_once("::")) {
        (Some((repo_a, path_a)), Some((repo_b, path_b))) => repo_a == repo_b && same_folder(path_a, path_b),
        _ => false,
    }
}

pub fn is_project_item(dom_id: &str, label: &str, repo: &str) -> bool {
    if repo.is_empty() || !dom_id.starts_with(PROJECT_OPTION) {
        return false;
    }
    let decoded = percent_decode(dom_id);
    if decoded.contains('|') {
        return false;
    }
    if decoded.to_ascii_lowercase().ends_with(&format!("/{}", repo.to_ascii_lowercase())) {
        return true;
    }
    let label = label.trim();
    label.len() >= repo.len()
        && label.is_char_boundary(repo.len())
        && label[..repo.len()].eq_ignore_ascii_case(repo)
        && label[repo.len()..].chars().next().is_none_or(char::is_whitespace)
}

pub fn is_sidebar_toggle(label: &str) -> bool {
    ["Toggle Sidebar", "切换侧边栏"].iter().any(|known| label.trim().eq_ignore_ascii_case(known))
}
