use fuyu_contracts_ai::ai::{Ask, Format, MAX_CHARS, MAX_IMAGE_BASE64, MAX_IMAGES, MAX_MESSAGES, MAX_SYSTEM, Picture, Role};
use fuyu_contracts_ai::codes;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Blob, Id};
use fuyu_system_net::net::Part;
use serde_json::Value;

use crate::trouble::Trouble;

const SYSTEM: &str = "You are a quick assistant on a desktop island. Answer briefly and directly, in the language of the user's last message. Use plain text or simple Markdown.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub role: &'static str,
    pub text: String,
    pub pictures: Vec<Picture>,
}

impl Turn {
    pub fn new(role: &'static str, text: impl Into<String>) -> Self {
        Self { role, text: text.into(), pictures: Vec::new() }
    }
}

pub fn instructed(instruction: String, text: &str) -> Vec<Turn> {
    vec![Turn::new("system", instruction), Turn::new("user", text)]
}

pub fn turns(ask: &Ask) -> Result<Vec<Turn>, Trouble> {
    let messages = &ask.messages;
    let asked = messages.last().is_some_and(|last| last.role == Role::User && !(last.text.trim().is_empty() && last.pictures.is_empty()));
    if !asked {
        return Err(Trouble::new(codes::ASK_EMPTY));
    }
    if messages.len() > MAX_MESSAGES || messages[0].role != Role::User {
        return Err(Trouble::new(codes::ASK_MESSAGES));
    }
    let system = ask.system.as_deref().map(str::trim).filter(|system| !system.is_empty()).unwrap_or(SYSTEM);
    if system.chars().count() > MAX_SYSTEM {
        return Err(Trouble::new(codes::ASK_MESSAGES));
    }
    if messages.iter().map(|message| message.text.chars().count()).sum::<usize>() > MAX_CHARS {
        return Err(Trouble::new(codes::ASK_TOO_LONG));
    }
    if messages.iter().map(|message| message.pictures.len()).sum::<usize>() > MAX_IMAGES {
        return Err(Trouble::new(codes::ASK_PICTURE));
    }
    let mut turns = vec![Turn::new("system", system)];
    for message in messages {
        if message.pictures.iter().any(|p| !matches!(p.format, Format::Png | Format::Jpeg | Format::Webp)) {
            return Err(Trouble::new(codes::ASK_PICTURE));
        }
        let role = match message.role {
            Role::User => "user",
            Role::Assistant if message.pictures.is_empty() => "assistant",
            Role::Assistant => return Err(Trouble::new(codes::ASK_MESSAGES)),
            _ => return Err(Trouble::new(codes::ASK_MESSAGES)),
        };
        turns.push(Turn { role, text: message.text.clone(), pictures: message.pictures.clone() });
    }
    Ok(turns)
}

pub async fn weigh(blobs: &dyn Blob, turns: &[Turn]) -> Result<(), Trouble> {
    for picture in turns.iter().flat_map(|turn| &turn.pictures) {
        let size = blobs.size(Caller::default(), Id::new(picture.blob)).await.unwrap_or_default();
        if size == 0 || size.div_ceil(3).saturating_mul(4) > MAX_IMAGE_BASE64 {
            return Err(Trouble::new(codes::ASK_PICTURE));
        }
    }
    Ok(())
}

fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

fn kind(format: Format) -> &'static str {
    match format {
        Format::Png => "image/png",
        Format::Jpeg => "image/jpeg",
        Format::Webp => "image/webp",
        _ => "application/octet-stream",
    }
}

pub fn body(model: &str, effort: Option<&str>, stream: bool, turns: &[Turn]) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut text = format!("{{\"model\":{},\"stream\":{stream},", quoted(model));
    if let Some(effort) = effort {
        text.push_str(&format!("\"reasoning_effort\":{},", quoted(effort)));
    }
    text.push_str("\"messages\":[");
    for (index, turn) in turns.iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        text.push_str(&format!("{{\"role\":{},\"content\":", quoted(turn.role)));
        if turn.pictures.is_empty() {
            text.push_str(&quoted(&turn.text));
        } else {
            text.push('[');
            if !turn.text.trim().is_empty() {
                text.push_str(&format!("{{\"type\":\"text\",\"text\":{}}},", quoted(&turn.text)));
            }
            for (index, picture) in turn.pictures.iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                text.push_str(&format!("{{\"type\":\"image_url\",\"image_url\":{{\"url\":\"data:{};base64,", kind(picture.format)));
                parts.push(Part::Text { text: std::mem::take(&mut text) });
                parts.push(Part::Blob { id: picture.blob, base64: true });
                text.push_str("\"}}");
            }
            text.push(']');
        }
        text.push('}');
    }
    text.push_str("]}");
    parts.push(Part::Text { text });
    parts
}
