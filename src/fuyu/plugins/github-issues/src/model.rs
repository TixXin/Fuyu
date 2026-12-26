use serde::{Deserialize, de::IgnoredAny};

pub const MAX_REPOS: usize = 20;
pub const FETCH_PAGE: usize = 50;
pub const MAX_PAGES: u32 = 4;
pub const SOFT_REFRESH_MS: u64 = 60_000;
pub const BUDGET_PER_HOUR: u64 = 50;
pub const FILTER_THRESHOLD: usize = 10;
pub const SAMPLE_REPO: &str = "TixXin/fuyu";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub updated_ms: Option<u64>,
    pub comments: u64,
    pub url: String,
    pub pull: bool,
}

#[derive(Deserialize)]
struct RawUser {
    login: String,
}

#[derive(Deserialize)]
struct RawIssue {
    number: u64,
    title: String,
    #[serde(default)]
    user: Option<RawUser>,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    comments: u64,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    pull_request: Option<IgnoredAny>,
    #[serde(default)]
    repository_url: String,
}

pub struct Page {
    pub issues: Vec<Issue>,
    pub repo: Option<String>,
}

pub fn read_page(body: &str) -> Option<Page> {
    let raw: Vec<RawIssue> = serde_json::from_str(body).ok()?;
    let repo = raw.first().and_then(|first| repo_of_api_url(&first.repository_url));
    let issues = raw
        .into_iter()
        .map(|raw| Issue {
            number: raw.number,
            title: raw.title,
            author: raw.user.map(|user| user.login).unwrap_or_default(),
            updated_ms: time_ms(&raw.updated_at),
            comments: raw.comments,
            url: raw.html_url,
            pull: raw.pull_request.is_some(),
        })
        .collect();
    Some(Page { issues, repo })
}

fn repo_of_api_url(url: &str) -> Option<String> {
    let (_, tail) = url.split_once("/repos/")?;
    parse_repo(tail)
}

pub fn same_repo(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

pub fn parse_repo(input: &str) -> Option<String> {
    let mut text = input.trim();
    let mut linked = false;
    for prefix in ["https://", "http://"] {
        text = strip(text, prefix).unwrap_or(text);
    }
    text = strip(text, "www.").unwrap_or(text);
    if let Some(rest) = strip(text, "github.com/") {
        text = rest;
        linked = true;
    }
    if linked {
        text = text.split(['#', '?']).next().unwrap_or_default();
    }
    let mut parts: Vec<&str> = text.trim_end_matches('/').split('/').collect();
    if linked {
        parts.truncate(2);
    }
    let [owner, name] = parts[..] else {
        return None;
    };
    let name = if name.len() > 4 && name.to_ascii_lowercase().ends_with(".git") { &name[..name.len() - 4] } else { name };
    let good = |part: &str| {
        !matches!(part, "" | "." | "..") && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
    };
    (good(owner) && good(name)).then(|| format!("{owner}/{name}"))
}

fn strip<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

pub fn labels(text: &str) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for part in text.split(',') {
        let label: String = part.trim().chars().take(50).collect();
        if !label.is_empty() && kept.len() < 10 && !kept.iter().any(|known| known.to_lowercase() == label.to_lowercase()) {
            kept.push(label);
        }
    }
    kept
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

pub fn issues_url(repo: &str, sort: &str, labels: &[String], page: u32) -> String {
    let mut url =
        format!("https://api.github.com/repos/{repo}/issues?state=open&sort={}&direction=desc&per_page={FETCH_PAGE}", encode(sort));
    if !labels.is_empty() {
        let joined: Vec<String> = labels.iter().map(|label| encode(label)).collect();
        url.push_str("&labels=");
        url.push_str(&joined.join(","));
    }
    if page > 1 {
        url.push_str(&format!("&page={page}"));
    }
    url
}

pub fn interval_minutes(chosen: u64, repos: usize) -> u64 {
    chosen.clamp(5, 120).max((repos as u64 * 60).div_ceil(BUDGET_PER_HOUR))
}

pub fn time_ms(text: &str) -> Option<u64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.split('-').map(str::parse::<i64>);
    let mut time = time.split(':').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let (hour, minute, second) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let month = if month > 2 { month - 3 } else { month + 9 };
    let of_year = (153 * month + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    u64::try_from((days * 86_400 + hour * 3_600 + minute * 60 + second) * 1_000).ok()
}
