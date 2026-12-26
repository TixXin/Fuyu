use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const TITLE_CHARS: usize = 120;
pub const TEMPLATE_CHARS: usize = 2_000;
const HEAD_BYTES: usize = 8 << 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub content: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    pub created_at: i64,
    pub modified_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_date: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub fn normalize_title(raw: &str) -> Option<String> {
    let joined = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = joined.chars().take(TITLE_CHARS).collect();
    (!cut.is_empty()).then_some(cut)
}

pub fn has_text(content: &str, template: &str) -> bool {
    let text = content.trim();
    !text.is_empty() && text != template.trim()
}

pub fn with_line(note: &str, line: &str) -> String {
    if line.is_empty() {
        note.to_owned()
    } else if note.trim().is_empty() {
        line.to_owned()
    } else if note.ends_with('\n') {
        format!("{note}{line}")
    } else {
        format!("{note}\n{line}")
    }
}

struct Tag<'a> {
    start: usize,
    end: usize,
    path: &'a str,
}

fn tags(line: &str) -> Vec<Tag<'_>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = line[from..].find("![") {
        let start = from + at;
        from = start + 2;
        let Some(label) = line[from..].find(']') else {
            break;
        };
        let Some(rest) = line[from + label + 1..].strip_prefix("(<") else {
            continue;
        };
        let opened = from + label + 3;
        let Some(length) = rest.find('>') else {
            continue;
        };
        let path = &rest[..length];
        if !rest[length + 1..].starts_with(')') || !path.to_ascii_lowercase().ends_with(".png") || path.len() < 5 {
            continue;
        }
        let end = opened + length + 2;
        found.push(Tag { start, end, path });
        from = end;
    }
    found
}

fn cut_tags(line: &str, wanted: impl Fn(&str) -> bool) -> Option<String> {
    let cut: Vec<Tag<'_>> = tags(line).into_iter().filter(|tag| wanted(tag.path)).collect();
    if cut.is_empty() {
        return None;
    }
    let mut kept = String::new();
    let mut from = 0;
    for tag in cut {
        kept.push_str(&line[from..tag.start]);
        kept.push(' ');
        from = tag.end;
    }
    kept.push_str(&line[from..]);
    while kept.contains("  ") {
        kept = kept.replace("  ", " ");
    }
    Some(kept.trim().to_owned())
}

pub fn image_paths(text: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for tag in text.lines().flat_map(tags) {
        if !paths.iter().any(|path| path == tag.path) {
            paths.push(tag.path.to_owned());
        }
    }
    paths
}

pub fn without_images(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        .filter_map(|line| match cut_tags(line, |_| true) {
            Some(left) => (!left.is_empty()).then_some(left),
            None => Some(line.trim().to_owned()),
        })
        .collect();
    lines.join("\n").trim().to_owned()
}

pub fn remove_image(note: &str, target: &str) -> String {
    let lines: Vec<String> = note
        .lines()
        .filter_map(|line| {
            let Some(left) = cut_tags(line, |path| path == target) else {
                return Some(line.to_owned());
            };
            let indent = &line[..line.len() - line.trim_start().len()];
            (!left.is_empty()).then(|| format!("{indent}{left}"))
        })
        .collect();
    lines.join("\n").trim_end().to_owned()
}

pub fn image_line(label: &str, path: &str, fallback: &str) -> String {
    let clean: String = label.chars().filter(|mark| !matches!(mark, ']' | '\r' | '\n')).collect();
    let label = match clean.trim() {
        "" => fallback,
        label => label,
    };
    let path: String = path.chars().filter(|mark| !matches!(mark, '<' | '>' | '\r' | '\n')).collect();
    format!("![{label}](<{}>)", path.trim())
}

fn spaced(rest: &str) -> Option<&str> {
    rest.starts_with(char::is_whitespace).then(|| rest.trim())
}

pub fn without_marker(line: &str) -> &str {
        let hashes = line.len() - line.trim_start_matches('#').len();
    if (1..=6).contains(&hashes)
        && let Some(rest) = spaced(&line[hashes..])
    {
        return rest;
    }
    if let Some(rest) = line.strip_prefix(['-', '*', '+', '•']).and_then(spaced) {
        return rest;
    }
    let digits = line.len() - line.trim_start_matches(|mark: char| mark.is_ascii_digit()).len();
    if digits > 0
        && let Some(rest) = line[digits..].strip_prefix(['.', ')', '、']).and_then(spaced)
    {
        return rest;
    }
    line.trim()
}

pub fn head(text: &str) -> &str {
    if text.len() <= HEAD_BYTES {
        return text;
    }
    let most = (0..=HEAD_BYTES).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
    let start = &text[..most];
    start.rfind('\n').map_or(start, |line| &start[..line])
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub title: String,
    pub preview: String,
    pub images: usize,
}

pub fn summary(content: &str, title: Option<&str>) -> Summary {
    let body = without_images(head(content));
    let images = image_paths(content).len();
    let mut lines = body.lines().map(str::trim).filter(|line| !line.is_empty());
    let title = match title.and_then(normalize_title) {
        Some(title) => title,
        None => lines.next().map(|line| match without_marker(line) {
            "" => line.to_owned(),
            bare => bare.to_owned(),
        }).unwrap_or_default(),
    };
    let preview = lines.map(without_marker).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" · ");
    Summary { title, preview, images }
}

pub fn sort(notes: &mut [&Note], now: i64) {
    notes.sort_by(|left, right| {
        right
            .pinned
            .cmp(&left.pinned)
            .then_with(|| right.modified_at.min(now).cmp(&left.modified_at.min(now)))
            .then_with(|| right.created_at.min(now).cmp(&left.created_at.min(now)))
            .then_with(|| left.id.cmp(&right.id))
    });
}
