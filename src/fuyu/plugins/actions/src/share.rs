use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::check::MOST_BYTES;
use crate::json;
use crate::transform::js_trim;
use crate::zip::{unzip, zip};

pub const LINK_PREFIX: &str = "fuyu://action/import?d=";
pub const MOST_LINK: usize = 8 * 1024;
const MOST_NAME: usize = 60;
pub const SUFFIX: &str = ".fuyuaction";

pub fn file_text(doc: &str) -> String {
    json::parse(doc).map_or_else(|_| doc.to_owned(), |found| format!("{}\n", found.stringify(2)))
}

pub fn file_name(title: &str, id: &str) -> String {
    let spaced: String = title.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
    let mut cleaned = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", ".");
    }
    let trim = |text: &str| text.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_owned();
    let mut base = trim(&trim(&cleaned).chars().take(MOST_NAME).collect::<String>());
    if base.is_empty() {
        base = trim(id.rsplit('/').next().unwrap_or_default());
    }
    if base.is_empty() {
        base = "action".into();
    }
    format!("{base}{SUFFIX}")
}

pub fn link(doc: &str) -> Option<String> {
    let compact = json::parse(doc).ok()?.stringify(0);
    let link = format!("{LINK_PREFIX}{}", URL_SAFE_NO_PAD.encode(zip(compact.as_bytes())));
    (link.len() <= MOST_LINK).then_some(link)
}

pub fn from_link(link: &str) -> Option<String> {
    let trimmed = js_trim(link);
    let rest = trimmed.get(..7).filter(|head| head.eq_ignore_ascii_case("fuyu://")).map(|_| &trimmed[7..])?;
    let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
    let (path, query) = rest.split_once('?')?;
    if !path.trim_end_matches('/').eq_ignore_ascii_case("action/import") {
        return None;
    }
    let mut found = query.split('&').filter_map(|pair| pair.strip_prefix("d="));
    let data = found.next()?;
    if data.is_empty() || found.next().is_some() || data.len() > MOST_BYTES * 2 {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(data.trim_end_matches('=')).ok()?;
    String::from_utf8(unzip(&bytes, MOST_BYTES)?).ok()
}
