use std::sync::Arc;

use fuyu_contracts_agents::Status;
use fuyu_libs_agents::{
    Chat, Recorded, TAIL, base_name, files, folders, head, lines, said, tail, timestamp, tool_line,
};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const HEAD: u64 = 64 << 10;

pub async fn chats(fs: Arc<dyn Fs>, folder: String) -> Vec<Chat> {
    let mut chats = Vec::new();
    for project in folders(&*fs, &format!("{folder}/sessions")).await {
        let name = base_name(&project);
        let cwd = if name.starts_with('-') { name.replace('-', "/") } else { String::new() };
        for file in files(&*fs, &project).await {
            if let Some(id) = base_name(&file).strip_suffix(".jsonl") {
                chats.push(Chat { id: id.to_owned(), folder: cwd.clone(), files: vec![file.clone()] });
            }
        }
    }
    chats
}

pub async fn read(fs: Arc<dyn Fs>, chat: Chat) -> Option<Recorded> {
    let file = chat.files.first()?;
    let mut one = Recorded { id: chat.id, folder: chat.folder, ..Recorded::default() };
    let mut first = String::new();
    if let Some(text) = head(&*fs, file, HEAD).await {
        for record in lines(&text) {
            if record["type"] == "session_start" {
                if let Some(cwd) = record["cwd"].as_str() {
                    cwd.clone_into(&mut one.folder);
                }
                let title = ["sessionTitle", "title"].iter().find_map(|key| record[*key].as_str());
                title.unwrap_or_default().trim().clone_into(&mut one.title);
            }
            if first.is_empty() {
                first = typed(&record).unwrap_or_default();
            }
        }
    }
    if let Some(text) = tail(&*fs, file, TAIL).await {
        lines(&text).for_each(|record| follow(&mut one, &record));
    }
    if one.prompt.is_empty() && first.is_empty() {
        return None;
    }
    if one.title.is_empty() {
        one.title = first;
    }
    Some(one)
}

fn shown<'a>(record: &'a Value, role: &str) -> Option<&'a Value> {
    let message = &record["message"];
    let shown = record["type"] == "message" && message["role"] == role && message["visibility"] != "hidden";
    shown.then_some(&message["content"])
}

fn typed(record: &Value) -> Option<String> {
    let text = said(shown(record, "user")?);
    let text = text.trim();
    let written = !text.is_empty() && !text.starts_with('<') && !text.starts_with("[Request interrupted");
    written.then(|| text.to_owned())
}

fn parts<'a>(content: &'a Value, kind: &str) -> Option<&'a Value> {
    content.as_array()?.iter().rfind(|part| part["type"] == kind)
}

fn follow(one: &mut Recorded, record: &Value) {
    let at = timestamp(&record["timestamp"]).unwrap_or(0);
    let status = if let Some(content) = shown(record, "user") {
        if said(content).trim().starts_with("[Request interrupted") {
            Status::Idle
        } else if let Some(prompt) = typed(record) {
            one.prompt.clone_from(&prompt);
            one.detail = prompt;
            one.reply.clear();
            one.turn_ms = at;
            Status::Working
        } else if parts(content, "tool_result").is_some() {
            Status::Working
        } else {
            return;
        }
    } else if let Some(content) = shown(record, "assistant") {
        let reply = said(content);
        let reply = reply.trim();
        if !reply.is_empty() {
            reply.clone_into(&mut one.reply);
            reply.clone_into(&mut one.detail);
        }
        match parts(content, "tool_use") {
            Some(call) => {
                if let Some(name) = call["name"].as_str() {
                    one.detail = tool_line(name, &call["input"]);
                }
                Status::Working
            }
            None if reply.is_empty() => return,
            None => Status::Done,
        }
    } else {
        return;
    };
    one.status = Some(status);
    one.at_ms = one.at_ms.max(at);
}
