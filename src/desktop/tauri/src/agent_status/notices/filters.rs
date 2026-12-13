use serde_json::Value;

use super::super::sessions::AgentSessionSummary;

const MAX_FILTERS: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SessionFilter {
    Folder(String),
    Prompt(String),
}

fn folder_key(path: &str) -> String {
    path.trim().replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn matches_pattern(pattern: &str, text: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let mut reached = vec![false; text.len() + 1];
    reached[0] = true;
    for wanted in pattern.chars() {
        if wanted == '*' {
            let first = reached.iter().position(|reached| *reached).unwrap_or(reached.len());
            reached.iter_mut().skip(first).for_each(|reached| *reached = true);
        } else {
            for at in (0..text.len()).rev() {
                reached[at + 1] = reached[at] && text[at] == wanted;
            }
            reached[0] = false;
        }
    }
    reached.iter().enumerate().any(|(at, reached)| *reached && text.get(at).is_none_or(|next| *next == '/'))
}

impl SessionFilter {
    pub(super) fn parse_all(saved: Option<&str>) -> Vec<Self> {
        let Some(Value::Array(items)) = saved.and_then(|text| serde_json::from_str(text).ok()) else { return Vec::new() };
        let mut filters: Vec<Self> = Vec::new();
        for item in &items {
            let Some(text) = item["value"].as_str().map(str::trim).filter(|text| !text.is_empty()) else { continue };
            let filter = match item["kind"].as_str() {
                Some("folder") => Self::Folder(folder_key(text)),
                Some("prompt") => Self::Prompt(text.to_lowercase()),
                _ => continue,
            };
            if !filters.contains(&filter) && filters.len() < MAX_FILTERS {
                filters.push(filter);
            }
        }
        filters
    }

    pub(super) fn hides(&self, session: &AgentSessionSummary) -> bool {
        match self {
            Self::Folder(folder) => {
                let Some(cwd) = session.cwd.as_deref().map(folder_key).filter(|cwd| !cwd.is_empty()) else { return false };
                if folder.contains('*') {
                    return folder.chars().any(|letter| !matches!(letter, '*' | '/')) && matches_pattern(folder, &cwd);
                }
                !folder.is_empty() && (cwd == *folder || cwd.strip_prefix(folder.as_str()).is_some_and(|rest| rest.starts_with('/')))
            }
            Self::Prompt(text) => [&session.title, &session.last_prompt].into_iter().flatten().any(|field| field.to_lowercase().contains(text.as_str())),
        }
    }
}

#[cfg(test)]
#[path = "filters_tests.rs"]
mod tests;
