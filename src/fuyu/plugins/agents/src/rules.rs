use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::Env;

pub const MOST_FILTERS: usize = 50;

const HOUR_MS: u64 = 3_600_000;
const HOURS: u64 = 24;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    pub agents: Vec<String>,
    pub folders: Vec<String>,
    pub prompts: Vec<String>,
    pub window_ms: u64,
}

pub fn folder_key(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

pub fn folder_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|part| !part.trim().is_empty())
        .unwrap_or_default()
}

fn glob(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let head = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(head) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(tail) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(found) = rest.find(part) else {
            return false;
        };
        rest = &rest[found + part.len()..];
    }
    rest.ends_with(tail)
}

fn under(folder: &str, filter: &str) -> bool {
    if !filter.contains('*') {
        return filter == folder
            || folder
                .strip_prefix(filter)
                .is_some_and(|rest| rest.starts_with('/'));
    }
    let ends = folder
        .match_indices('/')
        .map(|(at, _)| at)
        .chain([folder.len()]);
    ends.into_iter().any(|end| glob(filter, &folder[..end]))
}

impl Rules {
    pub fn read(env: &Env) -> Self {
        let hours: u64 = env.setting("sessionHours");
        let folders: Vec<String> = env.setting("hiddenFolders");
        let folders: Vec<String> = folders
            .iter()
            .map(|one| folder_key(one))
            .filter(|one| !one.replace(['*', '/'], "").is_empty())
            .take(MOST_FILTERS)
            .collect();
        let prompts: Vec<String> = env.setting("hiddenPrompts");
        let prompts = prompts
            .iter()
            .map(|one| one.trim().to_lowercase())
            .filter(|one| !one.is_empty())
            .take(MOST_FILTERS - folders.len())
            .collect();
        Self {
            agents: env.setting("hiddenAgents"),
            folders,
            prompts,
            window_ms: if hours == 0 { HOURS } else { hours } * HOUR_MS,
        }
    }

    pub fn hides(&self, session: &Session, now: u64) -> bool {
        let turn = !session.ended && session.status == Status::Done && session.your_turn;
        let old = session.status != Status::Waiting
            && !turn
            && now.saturating_sub(session.updated_ms) > self.window_ms;
        let folder = folder_key(&session.folder);
        let words = [&session.title, &session.last_prompt].map(|text| text.to_lowercase());
        old || self.agents.contains(&session.agent)
            || (!folder.is_empty() && self.folders.iter().any(|filter| under(&folder, filter)))
            || self
                .prompts
                .iter()
                .any(|word| words.iter().any(|text| text.contains(word)))
    }
}
