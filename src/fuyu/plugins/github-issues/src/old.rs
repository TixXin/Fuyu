use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{Fs, Read};
use fuyu_system_legacy::Legacy;
use serde_json::Value;

use crate::model::{MAX_REPOS, SAMPLE_REPO, labels, parse_repo, same_repo};

const FILE: &str = "plugins-v3/data/@fuyu/github-issues/config.json";
const LIMIT: usize = 256 * 1024;
const MINUTES: [u64; 6] = [5, 10, 15, 30, 60, 120];

#[derive(Debug, Default, PartialEq)]
pub struct Old {
    pub list: Option<(Vec<String>, bool)>,
    pub settings: BTreeMap<String, Value>,
}

fn repos(found: &Value) -> Option<Vec<String>> {
    let typed: Vec<&str> = match (found.get("repos"), found.get("reposText")) {
        (Some(Value::Array(items)), _) => items.iter().filter_map(Value::as_str).collect(),
        (_, Some(Value::String(text))) => vec![text],
        _ => return None,
    };
    let mut kept: Vec<String> = Vec::new();
    let parts = typed.iter().flat_map(|text| text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()));
    for repo in parts.filter_map(parse_repo) {
        if kept.len() < MAX_REPOS && !kept.iter().any(|known| same_repo(known, &repo)) {
            kept.push(repo);
        }
    }
    Some(kept)
}

fn minutes(found: &Value) -> Option<u64> {
    let typed = found.get("refreshMinutes")?;
    let number = typed.as_f64().or_else(|| typed.as_str()?.trim().parse().ok())?;
    let asked = number.round().clamp(5.0, 120.0) as u64;
    MINUTES.into_iter().find(|offered| *offered >= asked)
}

pub fn parse(raw: &str) -> Option<Old> {
    let found: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    found.as_object()?;
    let list = repos(&found)
        .map(|repos| {
            let sample = !repos.is_empty() && found.get("sample") == Some(&Value::Bool(true));
            (repos, sample)
        })
        .filter(|(repos, sample)| !(*sample && repos.len() == 1 && same_repo(&repos[0], SAMPLE_REPO)));
    let mut settings = BTreeMap::new();
    for (key, usual) in [
        ("includePulls", false),
        ("showUpdated", true),
        ("showComments", true),
        ("showAuthor", false),
        ("refreshOnOpen", true),
        ("notifyNew", false),
        ("showInBar", false),
    ] {
        if found.get(key).and_then(Value::as_bool) == Some(!usual) {
            settings.insert(key.to_owned(), Value::Bool(!usual));
        }
    }
    if let Some(shown @ (5 | 20 | 30)) = found.get("perRepo").and_then(Value::as_u64) {
        settings.insert("perRepo".to_owned(), Value::from(shown));
    }
    if let Some(sort @ ("created" | "comments")) = found.get("sort").and_then(Value::as_str) {
        settings.insert("sort".to_owned(), Value::from(sort));
    }
    let wanted = found.get("labels").and_then(Value::as_str).map(|text| labels(text).join(", "));
    if let Some(wanted) = wanted.filter(|wanted| !wanted.is_empty()) {
        settings.insert("labels".to_owned(), Value::from(wanted));
    }
    if let Some(every) = minutes(&found).filter(|every| *every != 15) {
        settings.insert("refreshMinutes".to_owned(), Value::from(every));
    }
    Some(Old { list, settings })
}

pub async fn fetch(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>) -> Result<Old, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(Old::default());
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let mut damaged = false;
    for path in [format!("{home}/{FILE}"), format!("{home}/{FILE}.bak")] {
        let request = Read { path, ..Read::default() };
        let text = match fs.read(Caller::default(), request).await {
            Ok(read) => match read.content {
                Content::Text(text) => Some(text),
                Content::Bytes(bytes) => String::from_utf8(bytes.0).ok(),
                _ => None,
            },
            Err(failure) if failure.code == Failure::NOT_FOUND => continue,
            Err(failure) => return Err(failure),
        };
        match text.filter(|text| text.len() <= LIMIT).and_then(|text| parse(&text)) {
            Some(old) => return Ok(old),
            None => damaged = true,
        }
    }
    if damaged {
        return Err(Failure::new(Failure::BAD_PARAMS, "the old GitHub Issues file cannot be read"));
    }
    Ok(Old::default())
}
