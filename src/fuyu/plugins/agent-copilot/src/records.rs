use std::sync::Arc;

use fuyu_contracts_agents::Status;
use fuyu_libs_agents::{Chat, Recorded, TAIL, base_name, folders, head, lines, tail, timestamp, tool_line};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const HEAD: u64 = 64 << 10;

pub async fn chats(fs: Arc<dyn Fs>, folder: String) -> Vec<Chat> {
    let dirs = folders(&*fs, &format!("{folder}/session-state")).await;
    let shown = dirs.into_iter().filter(|dir| !base_name(dir).starts_with('.'));
    shown
        .map(|dir| {
            let files = ["events.jsonl", "workspace.yaml"].map(|name| format!("{dir}/{name}"));
            Chat { id: base_name(&dir).to_owned(), folder: String::new(), files: files.to_vec() }
        })
        .collect()
}

fn yaml(text: &str, key: &str) -> String {
    let value = text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(':')).unwrap_or_default().trim();
    let quoted = |mark: char| value.strip_prefix(mark).and_then(|rest| rest.strip_suffix(mark));
    let value = match (quoted('"'), quoted('\'')) {
        (Some(inner), _) => inner.replace("\\\"", "\"").replace("\\\\", "\\"),
        (None, Some(inner)) => inner.replace("''", "'"),
        (None, None) => value.to_owned(),
    };
    if matches!(value.as_str(), "|" | ">" | "|-" | ">-" | "null" | "~") { String::new() } else { value }
}

pub async fn read(fs: Arc<dyn Fs>, chat: Chat) -> Option<Recorded> {
    let [events, workspace] = chat.files.as_slice() else { return None };
    let workspace = tail(&*fs, workspace, TAIL).await.unwrap_or_default();
    let name = Some(yaml(&workspace, "summary")).filter(|name| !name.is_empty());
    let mut one = Recorded {
        id: chat.id,
        folder: yaml(&workspace, "cwd"),
        title: name.unwrap_or_else(|| yaml(&workspace, "name")),
        ..Recorded::default()
    };
    if let Some(text) = tail(&*fs, events, TAIL).await {
        lines(&text).for_each(|record| follow(&mut one, &record));
    }
    if (one.title.is_empty() || one.folder.is_empty())
        && let Some(text) = head(&*fs, events, HEAD).await
    {
        for record in lines(&text) {
            if one.folder.is_empty() && record["type"] == "session.start" {
                one.folder = record["data"]["context"]["cwd"].as_str().unwrap_or_default().to_owned();
            }
            if one.title.is_empty() {
                one.title = typed(&record).unwrap_or_default();
            }
        }
    }
    (!one.prompt.is_empty() || !one.title.is_empty()).then_some(one)
}

fn typed(record: &Value) -> Option<String> {
    if record["type"] != "user.message" {
        return None;
    }
    let text = record["data"]["content"].as_str()?.trim();
    (!text.is_empty() && !text.starts_with('<')).then(|| text.to_owned())
}

fn follow(one: &mut Recorded, record: &Value) {
    let data = &record["data"];
    if !data["parentToolCallId"].is_null() || !record["agentId"].is_null() {
        return;
    }
    let at = timestamp(&record["timestamp"]).unwrap_or(0);
    let status = match record["type"].as_str().unwrap_or_default() {
        "user.message" => {
            let Some(prompt) = typed(record) else { return };
            one.prompt.clone_from(&prompt);
            one.detail = prompt;
            one.reply.clear();
            one.turn_ms = at;
            Status::Working
        }
        "assistant.turn_start" | "tool.execution_complete" => Status::Working,
        "tool.execution_start" => {
            if let Some(name) = data["toolName"].as_str() {
                one.detail = tool_line(name, &data["arguments"]);
            }
            Status::Working
        }
        "assistant.message" => {
            if let Some(reply) = data["content"].as_str().filter(|reply| !reply.trim().is_empty()) {
                reply.clone_into(&mut one.reply);
                reply.clone_into(&mut one.detail);
            }
            let call = data["toolRequests"].as_array().and_then(|calls| calls.last());
            match call.and_then(|call| Some((call["name"].as_str()?, &call["arguments"]))) {
                Some((name, arguments)) => {
                    one.detail = tool_line(name, arguments);
                    Status::Working
                }
                None => Status::Done,
            }
        }
        "abort" => Status::Idle,
        "session.task_complete" => {
            if let Some(summary) = data["summary"].as_str() {
                summary.clone_into(&mut one.reply);
            }
            Status::Done
        }
        "session.error" => Status::Failed,
        "session.shutdown" if one.status == Some(Status::Working) => Status::Idle,
        _ => return,
    };
    one.status = Some(status);
    one.at_ms = one.at_ms.max(at);
}
