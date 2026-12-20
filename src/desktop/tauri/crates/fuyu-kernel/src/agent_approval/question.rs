use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;

use super::decision::{Agent, Answers, Kind};

pub const MAX_QUESTIONS: usize = 32;
pub const MAX_OPTIONS: usize = 32;
pub const MAX_QUESTION_CHARS: usize = 4000;
pub const MAX_HEADER_CHARS: usize = 200;
pub const MAX_OPTION_LABEL_CHARS: usize = 500;
pub const MAX_OPTION_DESC_CHARS: usize = 2000;
pub const MAX_ANSWER_CHARS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalQuestionOption {
    pub label: String,
    #[serde(skip)]
    #[cfg_attr(feature = "ts-rs", ts(skip))]
    pub(super) raw_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub description: Option<String>,
}

impl HostApprovalQuestionOption {
    fn raw_label(&self) -> &str {
        if self.raw_label.is_empty() {
            &self.label
        } else {
            &self.raw_label
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalQuestion {
    pub question: String,
    #[serde(skip)]
    #[cfg_attr(feature = "ts-rs", ts(skip))]
    pub(super) raw_question: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub header: Option<String>,
    pub multi_select: bool,
    pub allow_custom: bool,
    pub options: Vec<HostApprovalQuestionOption>,
}

fn question_texts(value: &Value, max_chars: usize) -> Option<(String, String)> {
    let raw = value.get("question")?.as_str()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || raw.chars().count() > max_chars {
        return None;
    }
    Some((raw.to_owned(), trimmed.to_owned()))
}

pub(super) fn normalize_option_label(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn parse_option(value: &Value) -> Option<HostApprovalQuestionOption> {
    let obj = value.as_object()?;
    let raw = obj.get("label")?.as_str()?;
    let label = normalize_option_label(raw)?;
    if raw.chars().count() > MAX_OPTION_LABEL_CHARS {
        return None;
    }
    let description = obj
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.chars().count() <= MAX_OPTION_DESC_CHARS)
        .map(str::to_owned);
    Some(HostApprovalQuestionOption {
        label: label.to_owned(),
        raw_label: raw.to_owned(),
        description,
    })
}

fn parse_question(value: &Value) -> Option<HostApprovalQuestion> {
    let obj = value.as_object()?;
    let (raw_question, question) = question_texts(value, MAX_QUESTION_CHARS)?;
    let header = obj
        .get("header")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.chars().count() <= MAX_HEADER_CHARS)
        .map(str::to_owned);
    let multi_select = obj
        .get("multiSelect")
        .and_then(Value::as_bool)
        .or_else(|| obj.get("multiple").and_then(Value::as_bool))
        .unwrap_or(false);
    let allow_custom = obj
        .get("allowCustom")
        .and_then(Value::as_bool)
        .or_else(|| obj.get("custom").and_then(Value::as_bool))
        .unwrap_or(true);
    let options = match obj.get("options") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            if items.len() > MAX_OPTIONS {
                return None;
            }
            items.iter().filter_map(parse_option).collect()
        }
        Some(_) => return None,
    };
    if !allow_custom && options.is_empty() {
        return None;
    }
    Some(HostApprovalQuestion { question, raw_question, header, multi_select, allow_custom, options })
}

pub(super) fn extract_questions(agent: Agent, kind: Kind, tool_input: &Value) -> Option<Vec<HostApprovalQuestion>> {
    if kind != Kind::Question || agent.question_path().is_none() {
        return None;
    }
    let list = tool_input.get("questions")?.as_array()?;
    if list.is_empty() || list.len() > MAX_QUESTIONS {
        return None;
    }
    let mut seen = HashSet::with_capacity(list.len());
    let mut out = Vec::with_capacity(list.len());
    for entry in list {
        let item = parse_question(entry)?;
        if !seen.insert(item.question.clone()) {
            return None;
        }
        out.push(item);
    }
    Some(out)
}

fn clean_custom_answer(raw: &str) -> String {
    let replaced: String = raw
        .chars()
        .filter_map(|ch| match ch {
            '\r' | '\n' | '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();
    replaced.trim().to_owned()
}

fn find_option_index<'a>(options: &[(&'a str, &'a str)], candidate: &str) -> Option<usize> {
    options.iter().position(|(raw, _)| *raw == candidate).or_else(|| {
        normalize_option_label(candidate).and_then(|norm| options.iter().position(|(_, opt_norm)| *opt_norm == norm))
    })
}

pub(super) fn match_option_labels<'a>(
    options: &[(&'a str, &'a str)],
    multi_select: bool,
    raw_answer: &str,
) -> Option<Vec<&'a str>> {
    if let Some(index) = find_option_index(options, raw_answer) {
        return Some(vec![options[index].0]);
    }
    if !multi_select {
        return None;
    }
    let parts: Vec<&str> = raw_answer.split(", ").collect();
    if parts.is_empty() {
        return None;
    }
    let mut picked = HashSet::with_capacity(parts.len());
    for part in &parts {
        let index = find_option_index(options, part)?;
        if !picked.insert(index) {
            return None;
        }
    }
    let ordered: Vec<&'a str> = options
        .iter()
        .enumerate()
        .filter(|(index, _)| picked.contains(index))
        .map(|(_, (raw, _))| *raw)
        .collect();
    (!ordered.is_empty()).then_some(ordered)
}

pub(super) fn validate_answers(questions: &[HostApprovalQuestion], raw: &Answers) -> Result<Answers, &'static str> {
    if questions.is_empty() || raw.len() != questions.len() {
        return Err("Every question must have an answer.");
    }
    let mut cleaned = Answers::new();
    for question in questions {
        let Some(value) = raw.get(&question.question).or_else(|| {
            (!question.raw_question.is_empty()).then(|| raw.get(&question.raw_question)).flatten()
        }) else {
            return Err("Every question must have an answer.");
        };
        let key = if question.raw_question.is_empty() {
            question.question.clone()
        } else {
            question.raw_question.clone()
        };
        if value.chars().count() > MAX_ANSWER_CHARS {
            return Err("An answer exceeds the maximum length.");
        }
        let option_pairs: Vec<(&str, &str)> = question
            .options
            .iter()
            .map(|opt| (opt.raw_label(), opt.label.as_str()))
            .collect();
        if let Some(matched) = match_option_labels(&option_pairs, question.multi_select, value) {
            cleaned.insert(key, matched.join(", "));
            continue;
        }
        if !question.allow_custom {
            return Err("Custom answers are not allowed for this question.");
        }
        let custom = clean_custom_answer(value);
        if custom.is_empty() {
            return Err("Answers cannot be empty.");
        }
        cleaned.insert(key, custom);
    }
    Ok(cleaned)
}

#[cfg(test)]
#[path = "question_tests.rs"]
mod tests;
