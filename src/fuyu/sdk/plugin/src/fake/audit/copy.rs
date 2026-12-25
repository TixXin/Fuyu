use std::collections::BTreeSet;

use crate::{Texts, parse_texts};

pub(super) fn sections_of(texts: Texts) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for source in [texts.zh, texts.en] {
        if let Ok(entries) = parse_texts(source) {
            for key in entries.keys() {
                if let Some((section, _)) = key.split_once('.') {
                    out.insert(section.to_owned());
                }
            }
        }
        for line in source.lines().map(str::trim) {
            if let Some(sec) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')).map(str::trim)
                && !sec.is_empty()
            {
                out.insert(sec.to_owned());
            }
        }
    }
    out
}

pub(super) fn is_han(c: char) -> bool {
    matches!(
        c,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2FA1F}'
    )
}

fn missing_keys<'a>(text: &'a str, sections: &BTreeSet<String>) -> Vec<&'a str> {
    let mut found = Vec::new();
    for raw in text.split(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))) {
        let token = raw.trim_matches('.');
        let mut parts = token.split('.');
        if let (Some(seg), Some(key), None) = (parts.next(), parts.next(), parts.next())
            && !seg.is_empty()
            && sections.contains(seg)
            && key.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            && !found.contains(&token)
        {
            found.push(token);
        }
    }
    found
}

fn unfilled_placeholders(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let Some(open) = text[i..].find('{').map(|d| i + d) else {
            break;
        };
        let Some(end) = text[open + 1..].find(['}', '{']) else {
            break;
        };
        if text.as_bytes()[open + 1 + end] == b'}' {
            let inner = &text[open + 1..open + 1 + end];
            let written = open > 0 && text.as_bytes()[open - 1] == b'{' && text.as_bytes().get(open + end + 2) == Some(&b'}');
            if !written && !inner.is_empty() && inner.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                let whole = &text[open..=open + 1 + end];
                if !found.contains(&whole) {
                    found.push(whole);
                }
            }
            i = open + end + 2;
        } else {
            i = open + end + 1;
        }
    }
    found
}

pub(super) fn check_copy(
    place: &str,
    text: &str,
    sections: &BTreeSet<String>,
    english: bool,
    issues: &mut Vec<String>,
) {
    if text.is_empty() {
        return;
    }
    for key in missing_keys(text, sections) {
        issues.push(format!("[文案] {place}: 出现未翻译的文案键 \"{key}\"（文字：\"{text}\"）"));
    }
    for holder in unfilled_placeholders(text) {
        issues.push(format!("[文案] {place}: 出现未填上的占位 \"{holder}\"（文字：\"{text}\"）"));
    }
    if english && text.chars().any(is_han) {
        issues.push(format!("[文案] {place}: 英文界面出现汉字（文字：\"{text}\"）"));
    }
}

#[cfg(test)]
mod tests {
    use super::unfilled_placeholders;

    #[test]
    fn braces_doubled_on_purpose_are_not_a_hole_left_unfilled() {
        assert!(unfilled_placeholders("use {{input}} and {{prev}}").is_empty());
        assert_eq!(unfilled_placeholders("{n} of {{m}}"), ["{n}"]);
        assert_eq!(unfilled_placeholders("{{n}"), ["{n}"]);
    }
}
