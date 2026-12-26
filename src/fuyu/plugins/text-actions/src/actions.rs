use fuyu_contracts_ai::ai::{Ask, Message};
use fuyu_contracts_ai::codes;
use fuyu_contracts_ai::translator;
use fuyu_contracts_planner::todos::Add;
use fuyu_contracts_search::search;
use fuyu_plugin::Failure;
use serde::{Deserialize, Serialize};

pub const MAX_STORED_TEXT: usize = 20_000;
pub const MAX_SENT_TEXT: usize = 12_000;
pub const MAX_TRANSLATE_TEXT: usize = translator::MAX_CHARS;
pub const MAX_QUESTION_CHARS: usize = 500;
pub const MAX_TODO_TITLE: usize = 120;
pub const MAX_TODO_NOTE: usize = 1_000;
pub const MAX_SEARCH_QUERY: usize = search::MAX_TEXT;
pub const MAX_ANSWER_CHARS: usize = 32_000;
pub const MAX_QUOTE_DISPLAY: usize = 600;
pub const MAX_ANSWER_DISPLAY_BYTES: usize = 120 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiAction {
    Explain,
    Summarize,
    Rewrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BuiltInAction {
    Translate,
    Explain,
    Summarize,
    Rewrite,
    Ask,
    Todo,
    Search,
}

impl BuiltInAction {
    pub fn id(self) -> &'static str {
        match self {
            Self::Translate => "translate",
            Self::Explain => "explain",
            Self::Summarize => "summarize",
            Self::Rewrite => "rewrite",
            Self::Ask => "ask",
            Self::Todo => "todo",
            Self::Search => "search",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Translate => "languages",
            Self::Explain => "lightbulb",
            Self::Summarize => "file-text",
            Self::Rewrite => "pen-line",
            Self::Ask => "message-circle-question",
            Self::Todo => "square-check",
            Self::Search => "search",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Translate => "action.translate",
            Self::Explain => "action.explain",
            Self::Summarize => "action.summarize",
            Self::Rewrite => "action.rewrite",
            Self::Ask => "action.ask",
            Self::Todo => "action.todo",
            Self::Search => "action.search",
        }
    }

    pub fn as_ai(self) -> Option<AiAction> {
        match self {
            Self::Explain => Some(AiAction::Explain),
            Self::Summarize => Some(AiAction::Summarize),
            Self::Rewrite => Some(AiAction::Rewrite),
            Self::Translate | Self::Ask | Self::Todo | Self::Search => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResultAction {
    Translate,
    Explain,
    Summarize,
    Rewrite,
    Custom,
}

impl ResultAction {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Translate => "action.translate",
            Self::Explain => "action.explain",
            Self::Summarize => "action.summarize",
            Self::Rewrite => "action.rewrite",
            Self::Custom => "action.custom",
        }
    }

    pub fn is_markdown(self) -> bool {
        !matches!(self, Self::Translate)
    }

    pub fn row_id(self) -> Option<&'static str> {
        match self {
            Self::Translate => Some("translate"),
            Self::Explain => Some("explain"),
            Self::Summarize => Some("summarize"),
            Self::Rewrite => Some("rewrite"),
            Self::Custom => None,
        }
    }

    pub fn from_ai(action: AiAction) -> Self {
        match action {
            AiAction::Explain => Self::Explain,
            AiAction::Summarize => Self::Summarize,
            AiAction::Rewrite => Self::Rewrite,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Availability {
    pub translate: bool,
    pub ai: bool,
    pub ask: bool,
    pub todo: bool,
    pub search: bool,
}

pub fn built_in_actions(available: Availability) -> Vec<BuiltInAction> {
    let mut list = Vec::with_capacity(7);
    if available.translate {
        list.push(BuiltInAction::Translate);
    }
    if available.ai {
        list.extend([BuiltInAction::Explain, BuiltInAction::Summarize, BuiltInAction::Rewrite]);
    }
    if available.ask {
        list.push(BuiltInAction::Ask);
    }
    if available.todo {
        list.push(BuiltInAction::Todo);
    }
    if available.search {
        list.push(BuiltInAction::Search);
    }
    list
}

pub fn default_action_from_setting(value: &str) -> Option<BuiltInAction> {
    match value {
        "translate" => Some(BuiltInAction::Translate),
        "explain" => Some(BuiltInAction::Explain),
        "summarize" => Some(BuiltInAction::Summarize),
        "rewrite" => Some(BuiltInAction::Rewrite),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Problem {
    NotConfigured {
        #[serde(default)]
        detail: String,
    },
    AiOff,
    CutOff,
    Timeout,
    TooLongTranslate,
    Failed {
        #[serde(default)]
        message: String,
    },
}

pub fn problem_of(failure: &Failure) -> Problem {
    match failure.code.as_str() {
        codes::TOO_LONG => Problem::TooLongTranslate,
        Failure::NOT_READY => Problem::AiOff,
        codes::ASK_CUT_OFF | codes::CUT_OFF | codes::INTERRUPTED => Problem::CutOff,
        Failure::TIMEOUT | codes::NET_TIMEOUT => Problem::Timeout,
        codes::NO_KEY | codes::NO_ADDRESS | codes::NO_MODEL => Problem::NotConfigured { detail: String::new() },
        code if codes::kind(code) == codes::Kind::Setup => Problem::NotConfigured { detail: failure.message.clone() },
        _ => Problem::Failed { message: failure.message.clone() },
    }
}

fn is_extender(c: char) -> bool {
    matches!(
        c,
        '\u{200D}'
            | '\u{FE0E}'
            | '\u{FE0F}'
            | '\u{20E3}'
            | '\u{1F3FB}'..='\u{1F3FF}'
            | '\u{E0020}'..='\u{E007F}'
            | '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

fn retreat_cluster(text: &str, mut end: usize) -> usize {
    loop {
        while end > 0 {
            let Some(prev) = text[..end].chars().next_back() else {
                break;
            };
            if is_extender(prev) {
                end -= prev.len_utf8();
            } else {
                break;
            }
        }
        let Some(base) = text[..end].chars().next_back() else {
            return 0;
        };
        end -= base.len_utf8();
        if text[..end].ends_with('\u{200D}') {
            end -= '\u{200D}'.len_utf8();
            continue;
        }
        return end;
    }
}

pub fn take_safe(text: &str, max_chars: usize) -> (&str, bool) {
    if max_chars == 0 {
        return ("", !text.is_empty());
    }
    let Some((mut end, next)) = text.char_indices().nth(max_chars) else {
        return (text, false);
    };
    if is_extender(next) || text[..end].ends_with('\u{200D}') {
        end = retreat_cluster(text, end);
    }
    if end > 0 {
        let trailing_ri = text[..end].chars().rev().take_while(|&c| is_regional_indicator(c)).count();
        let after = text[end..].chars().next();
        if trailing_ri % 2 == 1
            && after.is_some_and(is_regional_indicator)
            && let Some(last) = text[..end].chars().next_back()
        {
            end -= last.len_utf8();
        }
    }
    (&text[..end], true)
}

pub fn take_bytes_safe(text: &str, max_bytes: usize) -> (&str, bool) {
    if text.len() <= max_bytes {
        return (text, false);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let chars = text[..end].chars().count();
    take_safe(text, chars)
}

pub fn is_cut_for_ai(text: &str) -> bool {
    text.trim().chars().nth(MAX_SENT_TEXT).is_some()
}

pub fn ai_request(action: AiAction, text: &str, locale: &str) -> (Ask, bool) {
    let zh = locale.starts_with("zh");
    let system = match (zh, action) {
        (true, AiAction::Explain) => "用户会给你一段从别的应用里选中的文字。用简体中文简洁地解释它：说清楚是什么意思，涉及的术语或背景各用一两句话交代。不要复述原文，不要寒暄。",
        (true, AiAction::Summarize) => "用户会给你一段从别的应用里选中的文字。用简体中文把要点总结成几条，每条一句话，按重要程度排。不要复述原文，不要寒暄。",
        (true, AiAction::Rewrite) => "用户会给你一段从别的应用里选中的文字。把它改写得更清楚、通顺，保持原意，也保持原来的语言和语气。只输出改写后的文字，不加说明。",
        (false, AiAction::Explain) => "The user gives you text selected in another app. Explain it briefly in English: what it means, with a sentence or two on any terms or background. Do not repeat the text and do not add pleasantries.",
        (false, AiAction::Summarize) => "The user gives you text selected in another app. Summarize its key points in English as a few one-sentence bullets, most important first. Do not repeat the text and do not add pleasantries.",
        (false, AiAction::Rewrite) => "The user gives you text selected in another app. Rewrite it to be clearer and smoother, keeping its meaning, language and tone. Reply with the rewritten text only.",
    };
    let (sent, cut) = take_safe(text.trim(), MAX_SENT_TEXT);
    let ask = Ask { messages: vec![Message::user(sent)], system: Some(system.to_owned()), choice: None };
    (ask, cut)
}

pub fn custom_question_request(question: &str, text: &str, locale: &str) -> (Ask, bool) {
    let system = if locale.starts_with("zh") {
        "你是浮屿里的助手。用户在别的应用里选中了一段文字来问你。结合这段选文直接、简短地回答用户的问题，不要寒暄。"
    } else {
        "You are the assistant inside Fuyu. The user selected text in another app and is asking a question about it. Answer directly and concisely based on the selection, without pleasantries."
    };
    let (asked, _) = take_safe(question.trim(), MAX_QUESTION_CHARS);
    let (sent, cut) = take_safe(text.trim(), MAX_SENT_TEXT);
    let user = format!("{asked}\n\n\"\"\"\n{sent}\n\"\"\"");
    let ask = Ask { messages: vec![Message::user(user)], system: Some(system.to_owned()), choice: None };
    (ask, cut)
}

pub fn todo_of(text: &str) -> Option<Add> {
    let mut first: Option<&str> = None;
    let mut whole = String::new();
    let mut whole_chars = 0usize;
    let mut whole_exceeded = false;
    for line in text.trim().lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if first.is_none() {
            first = Some(trimmed);
        }
        if !whole_exceeded {
            if !whole.is_empty() {
                if whole_chars >= MAX_TODO_NOTE {
                    whole_exceeded = true;
                    continue;
                }
                whole.push('\n');
                whole_chars += 1;
            }
            let room = MAX_TODO_NOTE.saturating_sub(whole_chars);
            let (part, cut) = take_safe(trimmed, room);
            whole.push_str(part);
            whole_chars += part.chars().count();
            if cut {
                whole_exceeded = true;
            }
        }
    }
    let first = first?;
    let (title_part, title_cut) = take_safe(first, MAX_TODO_TITLE);
    let title = if title_cut {
        let (short, _) = take_safe(first, MAX_TODO_TITLE.saturating_sub(1));
        format!("{short}…")
    } else {
        title_part.to_owned()
    };
    let note = (whole != title || whole_exceeded).then_some(whole);
    Some(Add { title, note, source: Some("text-actions".to_owned()), ..Add::default() })
}

pub fn search_query_of(text: &str) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut pending_space = false;
    for ch in text.trim().chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if count >= MAX_SEARCH_QUERY {
                break;
            }
            out.push(' ');
            count += 1;
            pending_space = false;
        }
        if count >= MAX_SEARCH_QUERY {
            break;
        }
        out.push(ch);
        count += 1;
    }
    if count >= MAX_SEARCH_QUERY {
        let (safe, _) = take_safe(&out, MAX_SEARCH_QUERY);
        safe.trim_end().to_owned()
    } else {
        out
    }
}
