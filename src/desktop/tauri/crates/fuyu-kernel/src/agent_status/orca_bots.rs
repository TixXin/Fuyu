use std::{path::Path, time::Duration};

use serde_json::Value;

use super::{
    orca::{self, is_chat_id, reply_snippet_matches},
    title::tab_shows_title,
};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(6);
const SESSION_ID_PREFIX: &str = "orca_session_id:";
const NO_ANSWER_CODES: [&str; 3] = ["no-cli", "not-started", "timeout"];

pub struct Wanted<'a> {
    pub session_id: Option<&'a str>,
    pub title: Option<&'a str>,
    pub last_message: Option<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Search {
    Matched(String),
    Guessed(String),
    Missed,
    NoList,
}

struct Chat {
    id: String,
    title: Option<String>,
    said: Option<String>,
    active_at: Option<f64>,
}

pub fn find(orca_exe: &Path, bot: &str, wanted: &Wanted, note: impl FnMut(String)) -> Search {
    let cli = orca::cli_path(orca_exe);
    find_with(bot, wanted, |args| orca::ask_cli(&cli, args, ANSWER_TIMEOUT), note)
}

fn find_with(bot: &str, wanted: &Wanted, ask: impl Fn(&[&str]) -> Result<Value, String>, mut note: impl FnMut(String)) -> Search {
    if let Some(session_id) = wanted.session_id.filter(|id| is_chat_id(id) && !id.starts_with('-')) {
        match ask(&["agent", "show", session_id, "--json"]).and_then(|answer| chat_of_session(&answer)) {
            Ok(id) => {
                note("chat=bot-session".to_string());
                return Search::Matched(id);
            }
            Err(code) => {
                note(format!("bot-session=failed({code})"));
                if NO_ANSWER_CODES.contains(&code.as_str()) {
                    return Search::Missed;
                }
            }
        }
    }
    let chats = match ask(&["bot", "chats", "--bot", bot, "--json"]).and_then(|answer| listed_chats(&answer)) {
        Ok(chats) => chats,
        Err(code) => {
            note(format!("bot-list=failed({code})"));
            return if NO_ANSWER_CODES.contains(&code.as_str()) { Search::Missed } else { Search::NoList };
        }
    };
    if chats.is_empty() {
        note("bot-list=empty".to_string());
        return Search::Missed;
    }
    if let Some(chat) = only_match(&chats, wanted) {
        note("chat=bot-list".to_string());
        return Search::Matched(chat.id.clone());
    }
    note(format!("bot-list=unmatched({})", chats.len()));
    let Some(chat) = latest(&chats) else {
        note("bot-list=no-times".to_string());
        return Search::Missed;
    };
    note("chat=bot-latest".to_string());
    Search::Guessed(chat.id.clone())
}

fn chat_of_session(answer: &Value) -> Result<String, String> {
    if answer["ok"] == true {
        let id = answer["result"]["orcaSessionId"].as_str().filter(|id| is_chat_id(id));
        return id.map(str::to_string).ok_or_else(|| "no-id".to_string());
    }
    let code = orca::error_code(answer);
    if code != "agent_provider_id" {
        return Err(code);
    }
    let mut ids: Vec<String> = answer["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .split(SESSION_ID_PREFIX)
        .skip(1)
        .map(|rest| rest.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect())
        .filter(|id: &String| is_chat_id(id))
        .collect();
    ids.dedup();
    match ids.as_slice() {
        [id] => Ok(id.clone()),
        _ => Err(code),
    }
}

fn listed_chats(answer: &Value) -> Result<Vec<Chat>, String> {
    if answer["ok"] != true {
        return Err(orca::error_code(answer));
    }
    let rows = answer["result"]["chats"].as_array().ok_or_else(|| "no-chats".to_string())?;
    let text = |value: &Value| value.as_str().filter(|text| !text.trim().is_empty()).map(str::to_string);
    Ok(rows
        .iter()
        .filter(|row| row["closed"] != true)
        .filter_map(|row| {
            let id = row["id"].as_str().filter(|id| is_chat_id(id))?.to_string();
            Some(Chat { id, title: text(&row["title"]), said: text(&row["lastSaid"]), active_at: row["lastActivityAt"].as_f64() })
        })
        .collect())
}

fn only_match<'a>(chats: &'a [Chat], wanted: &Wanted) -> Option<&'a Chat> {
    let only = |matches: &dyn Fn(&Chat) -> bool| {
        let mut found = chats.iter().filter(|chat| matches(chat));
        found.next().filter(|_| found.next().is_none())
    };
    let by_title = wanted
        .title
        .filter(|title| !title.trim().is_empty())
        .and_then(|title| only(&|chat| chat.title.as_deref().is_some_and(|shown| tab_shows_title(shown, title))));
    by_title.or_else(|| {
        let reply = wanted.last_message?;
        only(&|chat| chat.said.as_deref().is_some_and(|said| reply_snippet_matches(said, reply)))
    })
}

fn latest(chats: &[Chat]) -> Option<&Chat> {
    chats
        .iter()
        .filter_map(|chat| Some((chat, chat.active_at?)))
        .reduce(|best, next| if next.1 > best.1 { next } else { best })
        .map(|(chat, _)| chat)
}

#[cfg(test)]
#[path = "orca_bots_tests.rs"]
mod tests;
