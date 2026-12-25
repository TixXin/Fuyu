use std::sync::Arc;

use fuyu_contracts_agents::Status;
use fuyu_libs_agents::{
    Chat, Recorded, TAIL, base_name, files, folders, head, lines, said, tail, timestamp, tool_line,
};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const HEAD: u64 = 64 << 10;

pub async fn chats(fs: Arc<dyn Fs>, places: String) -> Vec<Chat> {
    let mut chats = Vec::new();
    for (agent, folder) in places.lines().filter_map(|line| line.split_once('\t')) {
        for project in folders(&*fs, &format!("{folder}/projects")).await {
            let held = if agent == "qwen" { format!("{project}/chats") } else { project };
            for file in files(&*fs, &held).await {
                let name = base_name(&file);
                if name.ends_with(".jsonl") && !name.starts_with("agent-") {
                    chats.push(Chat { id: agent.to_owned(), folder: String::new(), files: vec![file.clone()] });
                }
            }
        }
    }
    chats
}

pub async fn read(fs: Arc<dyn Fs>, chat: Chat) -> Option<Recorded> {
    let file = chat.files.first()?;
    let id = base_name(file).strip_suffix(".jsonl")?.to_owned();
    let mut one = Recorded { id, agent: chat.id, ..Recorded::default() };
    let mut first = String::new();
    if let Some(text) = head(&*fs, file, HEAD).await {
        for record in lines(&text).map(unwrapped) {
            if one.folder.is_empty() {
                record["cwd"].as_str().unwrap_or_default().clone_into(&mut one.folder);
            }
            if first.is_empty() {
                first = typed(&record).unwrap_or_default();
            }
        }
    }
    if let Some(text) = tail(&*fs, file, TAIL).await {
        lines(&text).map(unwrapped).for_each(|record| follow(&mut one, &record));
    }
    if one.prompt.is_empty() && first.is_empty() {
        return None;
    }
    if one.title.is_empty() {
        one.title = first;
    }
    Some(one)
}

fn unwrapped(record: Value) -> Value {
    let Value::Object(mut outer) = record else { return record };
    let Some(Value::Object(mut inner)) = outer.remove("payload") else { return Value::Object(outer) };
    for (key, value) in outer {
        if key != "type" {
            inner.entry(key).or_insert(value);
        }
    }
    Value::Object(inner)
}

fn content(record: &Value) -> &Value {
    let message = &record["message"];
    [&message["content"], &message["parts"], &record["content"]]
        .into_iter()
        .find(|one| !one.is_null())
        .unwrap_or(message)
}

fn role(record: &Value) -> &str {
    let kind = record["type"].as_str().unwrap_or_default();
    let kind = if kind == "message" { record["role"].as_str().unwrap_or_default() } else { kind };
    let aside = record["isMeta"] == true || record["isSidechain"] == true || record["subtype"].is_string();
    if aside { "" } else { kind }
}

fn parts(record: &Value) -> &[Value] {
    content(record).as_array().map(Vec::as_slice).unwrap_or_default()
}

fn words(record: &Value) -> String {
    let content = content(record);
    if content.is_string() {
        return said(content).trim().to_owned();
    }
    let texts = parts(record).iter().filter(|part| part["thought"] != true && part["type"] != "thinking");
    let texts: Vec<&str> = texts.filter_map(|part| part["text"].as_str()).map(str::trim).collect();
    texts.join("\n").trim().to_owned()
}

fn typed(record: &Value) -> Option<String> {
    if role(record) != "user" {
        return None;
    }
    let text = words(record);
    let asked = text.split_once("<user_query>").and_then(|(_, rest)| rest.split_once("</user_query>"));
    let text = asked.map_or(text.as_str(), |(query, _)| query).trim();
    let written = !text.is_empty() && !text.starts_with('<') && !text.starts_with("[Request interrupted");
    written.then(|| text.to_owned())
}

fn call(record: &Value) -> Option<(&str, &Value)> {
    if record["type"] == "function_call" {
        return Some((record["name"].as_str()?, &record["arguments"]));
    }
    parts(record).iter().rev().find_map(|part| {
        if part["type"] == "tool_use" {
            return Some((part["name"].as_str()?, &part["input"]));
        }
        let call = &part["functionCall"];
        Some((call["name"].as_str()?, &call["args"]))
    })
}

fn follow(one: &mut Recorded, record: &Value) {
    let at = timestamp(&record["timestamp"]).unwrap_or(0);
    let custom = ["customTitle", "aiTitle"].iter().find_map(|key| record[*key].as_str());
    let custom = custom.or_else(|| record["systemPayload"]["customTitle"].as_str());
    if let Some(title) = custom.map(str::trim).filter(|title| !title.is_empty()) {
        title.clone_into(&mut one.title);
    }
    let status = if let Some(prompt) = typed(record) {
        one.prompt.clone_from(&prompt);
        one.detail = prompt;
        one.reply.clear();
        one.turn_ms = at;
        Status::Working
    } else if role(record) == "user" && words(record).starts_with("[Request interrupted") {
        Status::Idle
    } else if let Some((name, arguments)) = call(record) {
        one.detail = tool_line(name, arguments);
        Status::Working
    } else if role(record) == "assistant" {
        let reply = words(record);
        if reply.is_empty() {
            return;
        }
        one.reply.clone_from(&reply);
        one.detail = reply;
        Status::Done
    } else {
        return;
    };
    one.status = Some(status);
    one.at_ms = one.at_ms.max(at);
}
