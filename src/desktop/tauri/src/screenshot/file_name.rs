use chrono::{DateTime, Local};

use super::source::Source;

pub(crate) const DEFAULT_TEMPLATE: &str = "Fuyu_{date}_{time}";
const MAX_CHARS: usize = 120;
const SEPARATORS: [char; 3] = ['_', '-', ' '];
const RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

pub(super) fn stem(template: Option<&str>, now: DateTime<Local>, source: Option<&Source>) -> String {
    let template = template.map(str::trim).filter(|template| !template.is_empty()).unwrap_or(DEFAULT_TEMPLATE);
    let filled = fill(template, now, source);
    if filled.is_empty() && template != DEFAULT_TEMPLATE {
        return fill(DEFAULT_TEMPLATE, now, source);
    }
    filled
}

fn fill(template: &str, now: DateTime<Local>, source: Option<&Source>) -> String {
    let app = source.map(|source| source.app.as_str()).unwrap_or_default();
    let title = source.and_then(|source| source.title.as_deref()).unwrap_or_default();
    let text = template
        .replace("{date}", &now.format("%Y-%m-%d").to_string())
        .replace("{time}", &now.format("%H-%M-%S").to_string())
        .replace("{app}", app)
        .replace("{title}", title);
    let mut stem = String::new();
    for c in text.chars() {
        let c = if c.is_whitespace() { ' ' } else { c };
        if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
            continue;
        }
        if SEPARATORS.contains(&c) && stem.ends_with(c) {
            continue;
        }
        stem.push(c);
    }
    let stem: String = stem.trim_matches(|c: char| SEPARATORS.contains(&c) || c == '.').chars().take(MAX_CHARS).collect();
    let stem = stem.trim_end_matches(|c: char| SEPARATORS.contains(&c) || c == '.').to_string();
    let base = stem.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let reserved = RESERVED.contains(&base.as_str()) || ((base.starts_with("COM") || base.starts_with("LPT")) && base.len() == 4 && base.ends_with(|c: char| c.is_ascii_digit()));
    if reserved { format!("{stem}_") } else { stem }
}
