use std::sync::Arc;

use fuyu_contracts_ai::ai::{Ai, Ask, Message, Piece};
use fuyu_contracts_ai::codes;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};

use crate::note::without_marker;

const PROMPT: &str = "Summarize the note into one concise plain-text title (6 to 16 Chinese characters or 3 to 7 English words) in the same language as the note. Output only the title, with no quotes, markdown, or trailing punctuation.";
const BODY_CHARS: usize = 4_000;
const TITLE_CHARS: usize = 40;
const QUOTES: [char; 12] = ['"', '\'', '“', '”', '‘', '’', '「', '」', '『', '』', '《', '》'];
const ENDINGS: [char; 9] = ['。', '.', '!', '！', '?', '？', ':', '：', ';'];

pub fn clean(raw: &str) -> String {
    let first = raw.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    let unquoted = first.trim_matches(|mark| QUOTES.contains(&mark) || matches!(mark, '【' | '】')).trim();
    let bare = without_marker(unquoted).trim_end_matches(|mark| ENDINGS.contains(&mark) || mark == '；');
    bare.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE_CHARS).collect()
}

pub fn problem(failure: &Failure) -> &'static str {
    let unset = codes::kind(&failure.code) == codes::Kind::Setup
        || [Failure::NOT_READY, Failure::NOT_FOUND].contains(&failure.code.as_str());
    if unset { "editor.aiUnavailable" } else { "editor.aiFailed" }
}

pub async fn suggest(ai: Arc<dyn Ai>, body: String) -> Result<String, Failure> {
    let request = Ask::new(vec![Message::user(body.chars().take(BODY_CHARS).collect::<String>())])
        .with_system(Some(PROMPT.to_owned()))
        .with_choice(None);
    let (out, collected) = collect::<Piece>();
    ai.ask(Caller::default(), request, out).await?;
    let answer: String = collected
        .take()?
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Text { text, .. } => Some(text),
            Piece::From { .. } => None,
            _ => None,
        })
        .collect();
    Ok(clean(&answer))
}
