use plugin_base::{host_service, Call};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::ipc::Channel;

use super::provider::{find_provider, is_loopback_url, Provider};
use super::request::{request, target_async, target_with, Pieces, Wait};
use super::{has_secret, saved_settings};
use crate::user_error::UserError;

const MAX_MESSAGES: usize = 40;
const MAX_CHARACTERS: usize = 20_000;
const MAX_SYSTEM_CHARACTERS: usize = 4_000;
const MAX_IMAGES: usize = 4;
const MAX_IMAGE_LENGTH: usize = 8 * 1024 * 1024;
const IMAGE_PREFIXES: [&str; 3] = ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/webp;base64,"];
const DEFAULT_SYSTEM: &str = "You are a quick assistant on a desktop island. Answer briefly and directly, in the language of the user's last message. Use plain text or simple Markdown.";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AskMessage {
    role: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    images: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub(super) text: String,
    pub(super) engine: &'static str,
    pub(super) local: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readiness {
    pub(super) engine: &'static str,
    pub(super) ready: bool,
    pub(super) local: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostReadiness {
    pub(super) engine: &'static str,
    pub(super) ready: bool,
    pub(super) local: bool,
    pub(super) images: bool,
}

const NOT_SET_UP: [&str; 4] = ["translation.noKey", "translation.noAddress", "translation.urlEmpty", "translation.noModel"];

#[tauri::command]
pub async fn ai_status(provider: Option<String>, base_url: Option<String>, model: Option<String>) -> Result<Readiness, UserError> {
    tauri::async_runtime::spawn_blocking(move || readiness(provider.as_deref(), base_url.as_deref(), model.as_deref()))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[host_service("translator.askStatus")]
async fn status_for_host(provider: Option<String>, model: Option<String>) -> Result<HostReadiness, UserError> {
    let choice = saved_settings::read().resolve_for_host_purpose(saved_settings::AiPurpose::Ask, provider.as_deref(), model.as_deref());
    let provider = choice.provider;
    let model = choice.model;
    let base = tauri::async_runtime::spawn_blocking(move || readiness(Some(&provider), None, model.as_deref()))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    Ok(HostReadiness {
        engine: base.engine,
        ready: base.ready,
        local: base.local,
        images: choice.images,
    })
}

fn readiness(provider: Option<&str>, base_url: Option<&str>, model: Option<&str>) -> Result<Readiness, UserError> {
    readiness_with(provider, base_url, model, |provider| {
        Ok(has_secret(provider)?.then(|| "present".to_string()))
    })
}

pub(super) fn readiness_with(
    provider: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
    read: impl FnOnce(&Provider) -> Result<Option<String>, UserError>,
) -> Result<Readiness, UserError> {
    match target_with(provider, base_url, model, None, read) {
        Ok(target) => Ok(Readiness { engine: target.provider.id, ready: true, local: is_loopback_url(&target.endpoint) }),
        Err(error) if NOT_SET_UP.contains(&error.code()) => Ok(Readiness { engine: find_provider(provider)?.id, ready: false, local: false }),
        Err(error) => Err(error),
    }
}

#[tauri::command]
pub async fn ask_ai(
    messages: Vec<AskMessage>,
    system: Option<String>,
    provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    on_chunk: Channel<String>,
) -> Result<Answer, UserError> {
    let send = |piece: String| on_chunk.send(piece).is_ok();
    ask(&messages, system.as_deref(), provider.as_deref(), base_url.as_deref(), model.as_deref(), reasoning_effort.as_deref(), &send).await
}

#[host_service("translator.ask", timeout_ms = 300_000)]
async fn ask_for_host(messages: Vec<AskMessage>, system: Option<String>, provider: Option<String>, model: Option<String>, call: &Call) -> Result<Answer, UserError> {
    let purpose = if messages.iter().any(|message| !message.images.is_empty()) {
        saved_settings::AiPurpose::Vision
    } else {
        saved_settings::AiPurpose::Ask
    };
    let choice = saved_settings::read().resolve_for_host_purpose(purpose, provider.as_deref(), model.as_deref());
    let send = |piece: String| call.progress(json!({ "piece": piece }));
    ask(&messages, system.as_deref(), Some(&choice.provider), None, choice.model.as_deref(), choice.reasoning_effort.as_deref(), &send).await
}

async fn ask(
    messages: &[AskMessage],
    system: Option<&str>,
    provider: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
    reasoning_effort: Option<&str>,
    on_piece: Pieces<'_>,
) -> Result<Answer, UserError> {
    let conversation = conversation(messages, system)?;
    let target = target_async(provider, base_url, model, reasoning_effort).await?;
    let local = is_loopback_url(&target.endpoint);
    let name = target.provider.name;
    let answered = request(&target, conversation, Wait::Conversation, Some(on_piece)).await.map_err(|error| for_answers(error, name))?;
    Ok(Answer { text: answered.text, engine: answered.engine, local })
}

pub(super) fn conversation(messages: &[AskMessage], system: Option<&str>) -> Result<Value, UserError> {
    let invalid = || UserError::new("ai.messages", "The conversation is not valid; start a new question.");
    let last = messages.last().ok_or_else(|| UserError::new("ai.empty", "Type a question first."))?;
    if last.role != "user" || (last.text.trim().is_empty() && last.images.is_empty()) {
        return Err(UserError::new("ai.empty", "Type a question first."));
    }
    if messages.len() > MAX_MESSAGES || messages[0].role != "user" {
        return Err(invalid());
    }
    let system = system.map(str::trim).filter(|system| !system.is_empty()).unwrap_or(DEFAULT_SYSTEM);
    if system.chars().count() > MAX_SYSTEM_CHARACTERS {
        return Err(invalid());
    }
    let characters: usize = messages.iter().map(|message| message.text.chars().count()).sum();
    if characters > MAX_CHARACTERS {
        return Err(UserError::new("ai.tooLong", format!("At most {MAX_CHARACTERS} characters in one conversation.")).arg("max", MAX_CHARACTERS));
    }
    let images: usize = messages.iter().map(|message| message.images.len()).sum();
    if images > MAX_IMAGES {
        return Err(UserError::new("ai.image", format!("At most {MAX_IMAGES} pictures in one conversation, as PNG, JPEG or WebP.")).arg("max", MAX_IMAGES));
    }
    let mut out = vec![json!({ "role": "system", "content": system })];
    for message in messages {
        out.push(match message.role.as_str() {
            "assistant" if message.images.is_empty() => json!({ "role": "assistant", "content": message.text }),
            "user" if message.images.is_empty() => json!({ "role": "user", "content": message.text }),
            "user" => json!({ "role": "user", "content": parts(message)? }),
            _ => return Err(invalid()),
        });
    }
    Ok(Value::Array(out))
}

fn parts(message: &AskMessage) -> Result<Vec<Value>, UserError> {
    let mut parts = Vec::new();
    if !message.text.trim().is_empty() {
        parts.push(json!({ "type": "text", "text": message.text }));
    }
    for image in &message.images {
        if !is_image(image) {
            return Err(UserError::new("ai.image", format!("At most {MAX_IMAGES} pictures in one conversation, as PNG, JPEG or WebP.")).arg("max", MAX_IMAGES));
        }
        parts.push(json!({ "type": "image_url", "image_url": { "url": image } }));
    }
    Ok(parts)
}

fn is_image(image: &str) -> bool {
    let Some(data) = IMAGE_PREFIXES.iter().find_map(|prefix| image.strip_prefix(prefix)) else { return false };
    image.len() <= MAX_IMAGE_LENGTH && !data.is_empty() && data.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
}

fn for_answers(error: UserError, name: &str) -> UserError {
    match error.code() {
        "translation.noResult" => UserError::new("ai.noAnswer", format!("{name} returned no answer.")).arg("service", name),
        "translation.cutOff" => UserError::new("ai.cutOff", format!("{name} stopped before finishing the answer; ask again or shorten the question.")).arg("service", name),
        _ => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(role: &str, text: &str) -> AskMessage {
        AskMessage { role: role.into(), text: text.into(), images: Vec::new() }
    }

    fn code(result: Result<Value, UserError>) -> &'static str {
        result.unwrap_err().code()
    }

    #[test]
    fn turns_keep_their_order_after_the_system_prompt() {
        let built = conversation(&[said("user", "一"), said("assistant", "二"), said("user", "三")], None).unwrap();
        let roles: Vec<&str> = built.as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"]);
        assert_eq!(built[0]["content"], DEFAULT_SYSTEM);
        assert_eq!(built[3]["content"], "三");
        assert_eq!(conversation(&[said("user", "x")], Some("  Be terse.  ")).unwrap()[0]["content"], "Be terse.");
        assert_eq!(conversation(&[said("user", "x")], Some("   ")).unwrap()[0]["content"], DEFAULT_SYSTEM);
    }

    #[test]
    fn pictures_go_as_image_parts_of_a_user_turn() {
        let picture = AskMessage { role: "user".into(), text: "这是什么".into(), images: vec!["data:image/png;base64,iVBORw0KGgo=".into()] };
        let built = conversation(&[picture], None).unwrap();
        assert_eq!(built[1]["content"][0], json!({ "type": "text", "text": "这是什么" }));
        assert_eq!(built[1]["content"][1]["image_url"]["url"], "data:image/png;base64,iVBORw0KGgo=");
        let only = AskMessage { role: "user".into(), text: " ".into(), images: vec!["data:image/webp;base64,UklGRg==".into()] };
        assert_eq!(conversation(&[only], None).unwrap()[1]["content"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn broken_conversations_are_refused_before_anything_is_sent() {
        assert_eq!(code(conversation(&[], None)), "ai.empty");
        assert_eq!(code(conversation(&[said("user", "  ")], None)), "ai.empty");
        assert_eq!(code(conversation(&[said("user", "x"), said("assistant", "y")], None)), "ai.empty");
        assert_eq!(code(conversation(&[said("assistant", "x"), said("user", "y")], None)), "ai.messages");
        assert_eq!(code(conversation(&[said("system", "x"), said("user", "y")], None)), "ai.messages");
        assert_eq!(code(conversation(&[said("user", "x"), said("tool", "y"), said("user", "z")], None)), "ai.messages");
        assert_eq!(code(conversation(&[said("user", "x")], Some(&"s".repeat(MAX_SYSTEM_CHARACTERS + 1)))), "ai.messages");
        let many: Vec<AskMessage> = (0..=MAX_MESSAGES).map(|index| said(if index % 2 == 0 { "user" } else { "assistant" }, "x")).collect();
        assert_eq!(code(conversation(&many, None)), "ai.messages");
        assert_eq!(code(conversation(&[said("user", &"字".repeat(MAX_CHARACTERS + 1))], None)), "ai.tooLong");
    }

    #[test]
    fn only_small_png_jpeg_or_webp_pictures_from_the_user_are_accepted() {
        let with = |role: &str, image: &str| AskMessage { role: role.into(), text: "x".into(), images: vec![image.into()] };
        assert_eq!(code(conversation(&[with("user", "https://example.com/a.png")], None)), "ai.image");
        assert_eq!(code(conversation(&[with("user", "data:image/svg+xml;base64,PHN2Zz4=")], None)), "ai.image");
        assert_eq!(code(conversation(&[with("user", "data:image/png;base64,")], None)), "ai.image");
        assert_eq!(code(conversation(&[with("user", "data:image/png;base64,abc\"}")], None)), "ai.image");
        let huge = format!("data:image/png;base64,{}", "A".repeat(MAX_IMAGE_LENGTH));
        assert_eq!(code(conversation(&[with("user", &huge)], None)), "ai.image");
        assert_eq!(code(conversation(&[with("user", "data:image/png;base64,AA=="), with("assistant", "data:image/png;base64,AA=="), said("user", "y")], None)), "ai.messages");
        let five = AskMessage { role: "user".into(), text: "x".into(), images: vec!["data:image/jpeg;base64,AA==".into(); MAX_IMAGES + 1] };
        assert_eq!(code(conversation(&[five], None)), "ai.image");
    }

    #[test]
    fn translation_wording_in_errors_becomes_answer_wording() {
        let missing = for_answers(UserError::new("translation.noResult", "x"), "DeepSeek");
        assert_eq!(missing.code(), "ai.noAnswer");
        assert_eq!(for_answers(UserError::new("translation.cutOff", "x"), "DeepSeek").code(), "ai.cutOff");
        assert_eq!(for_answers(UserError::new("translation.noKey", "x"), "DeepSeek").code(), "translation.noKey");
    }
}
