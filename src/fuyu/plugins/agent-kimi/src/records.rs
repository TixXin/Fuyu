use std::{collections::BTreeMap, sync::Arc};

use fuyu_contracts_agents::Status;
use fuyu_libs_agents::{Body, Chat, Recorded, TAIL, folders, lines, look, tail, timestamp};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const INDEX: u64 = 1 << 20;
const DETAIL_KEYS: [&str; 7] = ["command", "file_path", "path", "pattern", "url", "query", "description"];

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let texts = parts.iter().filter(|part| part["type"].as_str().is_none_or(|kind| kind == "text"));
            texts.filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    }
}

pub fn body(text: &str) -> Option<Body> {
    let mut value: Value = serde_json::from_str(text).ok()?;
    let object = value.as_object_mut()?;
    if let Some(typed) = object.get("prompt").filter(|prompt| prompt.is_array()).map(text_of) {
        object.insert("prompt".to_owned(), Value::String(typed));
    }
    for (theirs, ours) in [("response_text", "last_assistant_message"), ("session_title", "given_title")] {
        if let Some(said) = object.get(theirs).filter(|said| said.is_string()).cloned() {
            object.insert(ours.to_owned(), said);
        }
    }
    Body::read(&serde_json::to_string(&value).ok()?)
}

fn name(path: &str) -> &str {
    path.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or(path)
}

pub async fn chats(fs: Arc<dyn Fs>, folder: String) -> Vec<Chat> {
    let mut dirs = Vec::new();
    for workspace in folders(&*fs, &format!("{folder}/sessions")).await {
        dirs.extend(folders(&*fs, &workspace).await);
    }
    let index = tail(&*fs, &format!("{folder}/session_index.jsonl"), INDEX).await.unwrap_or_default();
    let known: BTreeMap<String, Value> =
        lines(&index).filter_map(|line| Some((name(line["sessionDir"].as_str()?).to_owned(), line))).collect();
    let candidates: Vec<String> =
        dirs.iter().flat_map(|dir| [format!("{dir}/state.json"), format!("{dir}/session-meta/state.json")]).collect();
    let there = look(&*fs, &candidates).await;
    dirs.iter()
        .zip(candidates.chunks(2).zip(there.chunks(2)))
        .filter_map(|(dir, (paths, found))| {
            let state = paths.iter().zip(found).find(|(_, stamp)| stamp.is_some())?.0.clone();
            let entry = known.get(name(dir));
            let said = |key: &str| entry.and_then(|entry| entry[key].as_str()).unwrap_or_default().to_owned();
            let files = vec![state, format!("{dir}/agents/main/wire.jsonl")];
            Some(Chat { id: said("sessionId"), folder: said("workDir"), files })
        })
        .collect()
}

fn first<const N: usize>(texts: [&str; N]) -> String {
    texts.into_iter().find(|text| !text.is_empty()).unwrap_or_default().to_owned()
}

pub async fn read(fs: Arc<dyn Fs>, chat: Chat) -> Option<Recorded> {
    let [state_path, wire_path] = chat.files.as_slice() else { return None };
    let state = tail(&*fs, state_path, TAIL).await?;
    let state: Value = serde_json::from_str(state.trim_start_matches('\u{feff}')).ok()?;
    let text = |key: &str| state[key].as_str().unwrap_or_default();
    let dir = state_path.trim_end_matches("/state.json").trim_end_matches("/session-meta");
    let mut one = Recorded {
        id: first([&chat.id, text("id"), name(dir)]),
        folder: first([&chat.folder, text("cwd"), text("workDir")]),
        title: text("title").to_owned(),
        prompt: text("lastPrompt").to_owned(),
        status: (text("lastTurnReason") == "failed").then_some(Status::Failed),
        hidden: state["archived"] == true || state["custom"]["child_session_kind"] == "child",
        ..Recorded::default()
    };
    if one.hidden {
        return Some(one);
    }
    if let Some(wire) = tail(&*fs, wire_path, TAIL).await {
        lines(&wire).for_each(|record| follow(&mut one, &record));
    }
    if one.at_ms == 0 {
        one.at_ms = timestamp(&state["updatedAt"]).or_else(|| timestamp(&state["createdAt"])).unwrap_or(0);
    }
    Some(one)
}

fn follow(one: &mut Recorded, record: &Value) {
    if record["agentId"].as_str().is_some_and(|agent| agent != "main") {
        return;
    }
    let time = timestamp(&record["time"]).unwrap_or(0);
    match record["type"].as_str().unwrap_or_default() {
        "turn.prompt" => {
            let typed = text_of(&record["input"]);
            if record["origin"]["kind"].as_str().is_none_or(|kind| kind == "user") && !typed.trim().is_empty() {
                one.prompt.clone_from(&typed);
                one.detail = typed;
            }
            one.reply.clear();
            one.status = Some(Status::Working);
            one.turn_ms = time;
        }
        "turn.ended" => {
            one.status = Some(match record["reason"].as_str().unwrap_or_default() {
                "failed" => Status::Failed,
                "cancelled" => Status::Idle,
                _ => Status::Done,
            });
        }
        "turn.cancel" if record["target"] != "queued" => one.status = Some(Status::Idle),
        "context.append_message" => {
            let message = &record["message"];
            if message["role"] != "assistant" || message["partial"] == true {
                return;
            }
            let said = text_of(&message["content"]);
            if !said.trim().is_empty() {
                one.reply.clone_from(&said);
                one.detail = said;
            }
            if let Some(tool) = tool_line(&message["toolCalls"]) {
                one.detail = tool;
            }
        }
        _ => return,
    }
    one.at_ms = one.at_ms.max(time);
}

fn tool_line(calls: &Value) -> Option<String> {
    let call = calls.as_array()?.last()?;
    let name = call["name"].as_str().or_else(|| call["function"]["name"].as_str())?;
    let given = if call["arguments"].is_null() { &call["function"]["arguments"] } else { &call["arguments"] };
    let arguments = match given {
        Value::String(text) => serde_json::from_str(text).unwrap_or_default(),
        other => other.clone(),
    };
    let what = DETAIL_KEYS.iter().find_map(|key| arguments[*key].as_str().filter(|text| !text.is_empty()));
    Some(format!("{name} {}", what.unwrap_or_default()).trim_end().to_owned())
}
