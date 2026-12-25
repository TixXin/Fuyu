use std::sync::Arc;

use fuyu_contracts_agents::Status;
use fuyu_libs_agents::{Chat, Recorded, TAIL, base_name, folders, head, lines, said, tail, timestamp, tool_line};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const HEAD: u64 = 64 << 10;

pub async fn chats(fs: Arc<dyn Fs>, folder: String) -> Vec<Chat> {
    let mut found = Vec::new();
    for project in folders(&*fs, &format!("{folder}/sessions")).await {
        for dir in folders(&*fs, &project).await {
            let files = ["events.jsonl", "chat_history.jsonl", "summary.json"].map(|name| format!("{dir}/{name}"));
            found.push(Chat { id: base_name(&dir).to_owned(), folder: String::new(), files: files.to_vec() });
        }
    }
    found
}

pub async fn read(fs: Arc<dyn Fs>, chat: Chat) -> Option<Recorded> {
    let [events, history, summary] = chat.files.as_slice() else { return None };
    let meta: Value = tail(&*fs, summary, TAIL).await.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut one = Recorded {
        id: Some(text(&meta["info"]["id"])).filter(|id| !id.is_empty()).unwrap_or(chat.id),
        folder: text(&meta["info"]["cwd"]),
        title: text(&meta["generated_title"]),
        ..Recorded::default()
    };
    if let Some(events) = tail(&*fs, events, TAIL).await {
        lines(&events).for_each(|record| event(&mut one, &record));
    }
    if one.hidden {
        return Some(one);
    }
    if let Some(chat) = tail(&*fs, history, TAIL).await {
        lines(&chat).for_each(|record| message(&mut one, &record));
    }
    if one.title.is_empty()
        && let Some(first) = head(&*fs, history, HEAD).await
    {
        one.title = lines(&first).find_map(|record| typed(&record)).unwrap_or_default();
    }
    (one.status.is_some() || !one.prompt.is_empty() || !one.title.is_empty()).then_some(one)
}

fn event(one: &mut Recorded, record: &Value) {
    let at = timestamp(&record["ts"]).unwrap_or(0);
    let status = match record["type"].as_str().unwrap_or_default() {
        "turn_started" => {
            one.turn_ms = at;
            one.hidden = record["session_relationship"].as_str().is_some_and(|relation| relation != "primary");
            Status::Working
        }
        "turn_ended" => match record["outcome"].as_str() {
            Some("completed") | None => Status::Done,
            Some("cancelled") => Status::Idle,
            Some(_) => Status::Failed,
        },
        "permission_requested" => Status::Waiting,
        "phase_changed" if record["phase"] == "permission_prompt" => Status::Waiting,
        "phase_changed" | "permission_resolved" | "tool_started" | "tool_completed" | "loop_started" | "first_token" => {
            Status::Working
        }
        _ => return,
    };
    if let Some(tool) = record["tool_name"].as_str().filter(|_| status != Status::Done) {
        one.detail = tool.to_owned();
    }
    one.status = Some(status);
    one.at_ms = one.at_ms.max(at);
}

fn typed(record: &Value) -> Option<String> {
    if record["type"] != "user" || record.get("synthetic_reason").is_some_and(|reason| !reason.is_null()) {
        return None;
    }
    let text = said(&record["content"]);
    let text = text.trim();
    (!text.is_empty() && !text.starts_with('<')).then(|| text.to_owned())
}

fn message(one: &mut Recorded, record: &Value) {
    if let Some(prompt) = typed(record) {
        one.prompt.clone_from(&prompt);
        one.detail = prompt;
        one.reply.clear();
        return;
    }
    if record["type"] != "assistant" {
        return;
    }
    let reply = said(&record["content"]);
    if !reply.trim().is_empty() {
        one.reply.clone_from(&reply);
        one.detail = reply;
    }
    if let Some(call) = record["tool_calls"].as_array().and_then(|calls| calls.last())
        && let Some(name) = call["name"].as_str()
    {
        one.detail = tool_line(name, &call["arguments"]);
    }
}
