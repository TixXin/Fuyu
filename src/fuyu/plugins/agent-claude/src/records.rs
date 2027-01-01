use std::{collections::BTreeMap, sync::Arc};

use fuyu_contracts_agents::Status;
use fuyu_libs_agents::{
    Chat, Recorded, TAIL, base_name, folders, lines, said, tail,
    text::{closing, root_of, typed},
    timestamp, tool_line,
};
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{At, Fs, Kind};
use serde_json::Value;

use crate::{desktop, known};

const DAY_MS: i64 = 86_400_000;
const INTERRUPTED: &str = "[Request interrupted by user";

async fn recent(fs: &dyn Fs, folder: &str) -> Vec<(i64, String)> {
    let mut found = Vec::new();
    for project in folders(fs, &format!("{folder}/projects")).await {
        let Ok(listing) = fs.list(Caller::default(), At::new(project.clone())).await else { continue };
        let records = listing.entries.into_iter().filter(|one| one.kind == Kind::File && one.name.ends_with(".jsonl"));
        found.extend(records.map(|one| (one.modified_ms.unwrap_or(0), format!("{project}/{}", one.name))));
    }
    let newest = found.iter().map(|(at, _)| *at).max().unwrap_or(0);
    found.retain(|(at, _)| *at == 0 || *at >= newest - DAY_MS);
    found
}

pub async fn chats(fs: Arc<dyn Fs>, folder: String) -> Vec<Chat> {
    let recent = recent(&*fs, &folder).await;
    let Some(oldest) = recent.iter().map(|(at, _)| *at).min() else { return Vec::new() };
    let kept: BTreeMap<String, String> = desktop::kept(&*fs, oldest).await;
    let chat = |(_, path): (i64, String)| {
        let id = base_name(&path).trim_end_matches(".jsonl").to_owned();
        let files = std::iter::once(path).chain(kept.get(&id).cloned()).collect();
        Chat { id, folder: String::new(), files }
    };
    recent.into_iter().map(chat).collect()
}

pub async fn read(fs: Arc<dyn Fs>, chat: Chat) -> Option<Recorded> {
    let record = chat.files.first()?;
    let text = tail(&*fs, record, TAIL).await?;
    let mut one = parse(&text)?;
    one.id = chat.id;
    one.folder = root_of(&one.folder, record, "");
    one.record.clone_from(record);
    if let Some(app) = chat.files.get(1)
        && let Some((title, archived)) = desktop::about(&*fs, app).await
    {
        one.hidden = archived;
        if !title.trim().is_empty() {
            one.title = title;
        }
    }
    Some(one)
}

fn parse(text: &str) -> Option<Recorded> {
    let mut one = Recorded { title: known::parse(text).title, ..Recorded::default() };
    for line in lines(text) {
        if line["isSidechain"] == true || line["isMeta"] == true || line["isCompactSummary"] == true {
            continue;
        }
        if line["entrypoint"].as_str().is_some_and(|from| from.starts_with("sdk")) {
            return None;
        }
        if let Some(cwd) = line["cwd"].as_str().filter(|cwd| !cwd.is_empty()) {
            cwd.clone_into(&mut one.folder);
        }
        match line["type"].as_str() {
            Some("user") => asked(&mut one, &line),
            Some("assistant") => answered(&mut one, &line),
            _ => continue,
        }
        one.at_ms = timestamp(&line["timestamp"]).unwrap_or(0).max(one.at_ms);
    }
    (one.at_ms > 0).then_some(one)
}

fn asked(one: &mut Recorded, line: &Value) {
    let content = &line["message"]["content"];
    if content.as_array().is_some_and(|parts| parts.iter().any(|part| part["type"] == "tool_result")) {
        one.status = Some(Status::Working);
        return;
    }
    let text = said(content);
    if text.trim_start().starts_with(INTERRUPTED) {
        one.status = Some(Status::Idle);
        return;
    }
    if text.trim().is_empty() {
        return;
    }
    one.status = Some(Status::Working);
    one.turn_ms = timestamp(&line["timestamp"]).unwrap_or(0);
    one.reply.clear();
    one.closing.clear();
    one.prompt = typed(&text).trim().to_owned();
    one.detail.clone_from(&one.prompt);
}

fn answered(one: &mut Recorded, line: &Value) {
    let message = &line["message"];
    let reply = said(&message["content"]);
    if !reply.trim().is_empty() {
        one.reply = reply;
    }
    let call = message["content"].as_array().and_then(|parts| parts.iter().rfind(|part| part["type"] == "tool_use"));
    if let Some(name) = call.and_then(|call| call["name"].as_str()) {
        let closing = closing(name, &call.unwrap_or(&Value::Null)["input"]);
        if !closing.is_empty() {
            one.closing = closing;
        }
        one.detail = tool_line(name.rsplit("__").next().unwrap_or(name), &call.unwrap_or(&Value::Null)["input"]);
    }
    one.status = Some(match message["stop_reason"].as_str() {
        _ if line["isApiErrorMessage"] == true => Status::Failed,
        Some("tool_use" | "pause_turn") | None => Status::Working,
        Some(_) => Status::Done,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: &str, kind: &str, rest: &str) -> String {
        format!(r#"{{"type":"{kind}","timestamp":"2026-12-31T05:{at}.000Z","cwd":"/work/app/src",{rest}}}"#)
    }

    #[test]
    fn a_turn_that_ended_is_done_and_what_the_app_writes_later_does_not_count() {
        let text = [
            line("10:00", "user", r#""message":{"content":"哪 7 个插件？"}"#),
            line("10:05", "assistant", r#""message":{"stop_reason":"tool_use","content":[{"type":"tool_use","name":"Bash","input":{"command":"ls"}}]}"#),
            line("10:06", "user", r#""message":{"content":[{"type":"tool_result","content":"a"}]}"#),
            line("10:09", "assistant", r#""message":{"stop_reason":"end_turn","content":[{"type":"text","text":"这 7 个。要改吗？\n\n↩"}]}"#),
            line("50:00", "system", r#""subtype":"stop_hook_summary""#),
            line("50:01", "user", r#""isCompactSummary":true,"message":{"content":"continued"}"#),
        ];
        let one = parse(&text.join("\n")).expect("a conversation");
        assert_eq!((one.status, one.at_ms - one.turn_ms), (Some(Status::Done), 9_000));
        assert_eq!((one.prompt.as_str(), one.reply.as_str(), one.folder.as_str()), ("哪 7 个插件？", "这 7 个。要改吗？\n\n↩", "/work/app/src"));
        let going = parse(&text[..3].join("\n")).expect("a conversation");
        assert_eq!((going.status, going.detail.as_str()), (Some(Status::Working), "Bash ls"));
    }

    #[test]
    fn a_program_that_only_asks_once_is_left_out() {
        assert!(parse(&line("10:00", "user", r#""entrypoint":"sdk-cli","message":{"content":"hi"}"#)).is_none());
        assert!(parse(&line("10:00", "system", r#""subtype":"x""#)).is_none());
    }
}
