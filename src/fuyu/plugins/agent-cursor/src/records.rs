use std::sync::Arc;

use fuyu_contracts_agents::Status;
use fuyu_libs_agents::{Chat, Recorded, TAIL, base_name, folders, head, lines, said, tail, tool_line};
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{Fs, Kind, MAX_STAT, Stat};
use serde_json::Value;

const HEAD: u64 = 64 << 10;
const DEEPEST: usize = 24;

pub async fn chats(fs: Arc<dyn Fs>, folder: String) -> Vec<Chat> {
    let mut found = Vec::new();
    for project in folders(&*fs, &format!("{folder}/projects")).await {
        for session in folders(&*fs, &format!("{project}/agent-transcripts")).await {
            let id = base_name(&session).to_owned();
            let files = vec![format!("{session}/{id}.jsonl")];
            found.push(Chat { id, folder: String::new(), files });
        }
    }
    found
}

pub async fn read(fs: Arc<dyn Fs>, chat: Chat) -> Option<Recorded> {
    let file = chat.files.first()?;
    let mut one = Recorded { id: chat.id, ..Recorded::default() };
    if let Some(text) = tail(&*fs, file, TAIL).await {
        lines(&text).for_each(|record| follow(&mut one, &record));
    }
    let start = head(&*fs, file, HEAD).await.unwrap_or_default();
    one.title = lines(&start).find_map(|record| typed(&record)).unwrap_or_default();
    if one.title.is_empty() && one.prompt.is_empty() {
        return None;
    }
    if let Some(project) = file.rsplit('/').nth(3) {
        one.folder = workspace(&*fs, project).await;
    }
    Some(one)
}

pub fn asked(text: &str) -> &str {
    let inner = text.split_once("<user_query>").and_then(|(_, rest)| rest.split_once("</user_query>"));
    inner.map_or(text, |(inner, _)| inner).trim()
}

fn typed(record: &Value) -> Option<String> {
    if record["role"] != "user" {
        return None;
    }
    let text = said(&record["message"]["content"]);
    let text = asked(&text);
    (!text.is_empty() && !text.starts_with('<')).then(|| text.to_owned())
}

fn follow(one: &mut Recorded, record: &Value) {
    if record["type"] == "turn_ended" {
        one.status = Some(if record["status"] == "error" { Status::Failed } else { Status::Done });
        return;
    }
    match record["role"].as_str() {
        Some("user") => {
            if let Some(prompt) = typed(record) {
                one.prompt.clone_from(&prompt);
                one.detail = prompt;
                one.reply.clear();
                one.status = Some(Status::Working);
            }
        }
        Some("assistant") => {
            let content = &record["message"]["content"];
            let reply = said(content).trim().to_owned();
            if !reply.is_empty() {
                one.reply.clone_from(&reply);
                one.detail = reply;
            }
            let call = content.as_array().and_then(|parts| parts.iter().rev().find(|part| part["type"] == "tool_use"));
            match call.and_then(|call| Some((call["name"].as_str()?, &call["input"]))) {
                Some((name, input)) => {
                    one.detail = tool_line(name, input);
                    one.status = Some(Status::Working);
                }
                None if !one.reply.is_empty() => one.status = Some(Status::Done),
                None => {}
            }
        }
        _ => {}
    }
}

async fn workspace(fs: &dyn Fs, project: &str) -> String {
    let drive = project
        .split_once('-')
        .filter(|(drive, _)| drive.len() == 1 && drive.bytes().all(|byte| byte.is_ascii_alphabetic()));
    let (mut path, mut rest) = drive.map_or((String::new(), project), |(drive, rest)| (format!("{drive}:"), rest));
    for _ in 0..DEEPEST {
        rest = rest.trim_start_matches('-');
        if rest.is_empty() {
            return path;
        }
        let ends: Vec<usize> = rest.match_indices('-').map(|(at, _)| at).chain([rest.len()]).take(MAX_STAT).collect();
        let paths = ends.iter().map(|end| format!("{path}/{}", &rest[..*end])).collect();
        let Ok(found) = fs.stat(Caller::default(), Stat::new(paths)).await else { return String::new() };
        let Some(at) = found.iter().rposition(|one| one.kind == Some(Kind::Dir)) else { return String::new() };
        path = format!("{path}/{}", &rest[..ends[at]]);
        rest = &rest[ends[at]..];
    }
    String::new()
}
