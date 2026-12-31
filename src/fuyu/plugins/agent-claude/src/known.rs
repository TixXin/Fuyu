use std::sync::Arc;

use fuyu_libs_agents::{Known, TAIL, lines, tail};
use fuyu_system_data::fs::Fs;
use serde_json::Value;

const STANDARD_WINDOW: u64 = 200_000;
const LONG_WINDOW: u64 = 1_000_000;

fn numbers<'a>(parts: impl Iterator<Item = &'a str>) -> Vec<u32> {
    parts.map_while(|part| part.parse().ok().filter(|_| part.len() <= 2)).collect()
}

fn family(model: &str) -> Option<(&str, Vec<u32>)> {
    let name = model.rsplit('/').next().unwrap_or(model).trim_end_matches("[1m]");
    let mut parts = name.split_once("claude-")?.1.split('-');
    let family = parts.next().filter(|family| family.starts_with(|ch: char| ch.is_ascii_alphabetic()))?;
    Some((family, numbers(parts)))
}

pub fn model_name(model: &str) -> String {
    let Some((family, numbers)) = family(model) else {
        return if model.starts_with('<') { String::new() } else { model.to_owned() };
    };
    let version = numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
    let (first, rest) = family.split_at(1);
    format!("{}{rest} {version}", first.to_ascii_uppercase()).trim_end().to_owned()
}

fn window(model: &str) -> Option<u64> {
    if model.ends_with("[1m]") {
        return Some(LONG_WINDOW);
    }
    let (family, numbers) = family(model)?;
    let version = (*numbers.first()?, numbers.get(1).copied().unwrap_or(0));
    let long = match family {
        "fable" | "mythos" => true,
        "opus" | "sonnet" => version >= (4, 6),
        "haiku" => version >= (5, 0),
        _ => return None,
    };
    Some(if long { LONG_WINDOW } else { STANDARD_WINDOW })
}

fn used(usage: &Value) -> u64 {
    ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().filter_map(|key| usage[*key].as_u64()).sum()
}

pub fn parse(text: &str) -> Known {
    let mut known = Known::default();
    let mut made = String::new();
    for line in lines(text) {
        match line["type"].as_str() {
            Some("custom-title") => {
                if let Some(title) = line["customTitle"].as_str() {
                    title.clone_into(&mut known.title);
                }
            }
            Some("ai-title") => {
                if let Some(title) = line["aiTitle"].as_str() {
                    title.clone_into(&mut made);
                }
            }
            Some("assistant") if line["isSidechain"] != true => {
                let message = &line["message"];
                let Some(model) = message["model"].as_str().filter(|model| !model.starts_with('<')) else { continue };
                known.model = match line["effort"].as_str().filter(|effort| !effort.is_empty()) {
                    Some(effort) => format!("{} · {effort}", model_name(model)),
                    None => model_name(model),
                };
                known.context_used = used(&message["usage"]);
                known.context_window = window(model).unwrap_or_default();
            }
            _ => {}
        }
    }
    if known.title.trim().is_empty() {
        known.title = made;
    }
    known
}

pub async fn read(fs: Arc<dyn Fs>, record: String) -> Known {
    tail(&*fs, &record, TAIL).await.map(|text| parse(&text)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_called_what_people_call_it() {
        for (model, name) in [
            ("claude-opus-5-6", "Opus 5.6"),
            ("claude-haiku-4-5-20251001", "Haiku 4.5"),
            ("claude-sonnet-4-5[1m]", "Sonnet 4.5"),
            ("us.anthropic.claude-opus-4-6-v1", "Opus 4.6"),
            ("glm-4.6", "glm-4.6"),
            ("<synthetic>", ""),
        ] {
            assert_eq!(model_name(model), name);
        }
    }

    #[test]
    fn the_name_the_user_gave_wins_and_the_last_answer_tells_the_context() {
        let text = r#"{"type":"assistant","message":{"model":"claude-haiku-4-5","usage":{"input_tokens":1,"cache_read_input_tokens":99999}}}
{"type":"custom-title","customTitle":"[修复] 会话标题"}
{"type":"ai-title","aiTitle":"Fix the title"}
{"type":"assistant","isSidechain":true,"message":{"model":"claude-haiku-4-5","usage":{"input_tokens":5}}}
{"type":"assistant","effort":"high","message":{"model":"claude-opus-5-6","usage":{"input_tokens":2,"cache_creation_input_tokens":14998,"cache_read_input_tokens":577000}}}
{"type":"assistant","message":{"model":"<synthetic>","usage":{"input_tokens":0}}}"#;
        let known = parse(text);
        assert_eq!((known.title.as_str(), known.model.as_str()), ("[修复] 会话标题", "Opus 5.6 · high"));
        assert_eq!((known.context_used, known.context_window), (592_000, 1_000_000));
        assert_eq!(parse(r#"{"type":"ai-title","aiTitle":"Fix the title"}"#).title, "Fix the title");
        assert_eq!(parse("not json"), Known::default());
    }

    #[test]
    fn only_a_known_model_has_a_window() {
        assert_eq!(["glm-4.6", "claude-haiku-4-5", "claude-sonnet-4-5[1m]"].map(window), [None, Some(STANDARD_WINDOW), Some(LONG_WINDOW)]);
    }
}
