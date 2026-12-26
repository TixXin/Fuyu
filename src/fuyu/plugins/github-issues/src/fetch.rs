use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_net::net::{Chunk, Net, Request, Validators};
use serde::Deserialize;

use crate::model::{FETCH_PAGE, Issue, MAX_PAGES, issues_url, parse_repo, read_page};

const TIMEOUT_MS: u32 = 15_000;

pub struct Query {
    pub repo: String,
    pub sort: String,
    pub labels: Vec<String>,
    pub etag: Option<String>,
    pub include_pulls: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    pub remaining: u64,
    pub reset_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Missing,
    Rate,
    Other(String),
}

#[derive(Debug)]
pub enum Outcome {
    Unchanged,
    Fetched { issues: Vec<Issue>, more: bool, etag: Option<String>, moved_to: Option<String> },
    Failed(Problem),
}

#[derive(Debug)]
pub struct Answer {
    pub repo: String,
    pub key: String,
    pub rate: Option<Rate>,
    pub outcome: Outcome,
}

struct Reply {
    status: u16,
    url: String,
    rate: Option<Rate>,
    etag: Option<String>,
    body: String,
}

async fn get(net: &Arc<dyn Net>, url: String, etag: Option<String>) -> Result<Reply, Failure> {
    let headers = [
        ("Accept", "application/vnd.github+json"),
        ("X-GitHub-Api-Version", "2022-11-28"),
        ("User-Agent", "Fuyu-GitHub-Issues"),
    ];
    let request = Request::new(url)
        .with_method("GET".to_owned())
        .with_headers(headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect())
        .with_total_timeout_ms(TIMEOUT_MS)
        .with_unless(Validators::new().with_etag(etag).with_last_modified(None));
    let (out, heard) = collect::<Chunk>();
    net.request(Caller::default(), request, out).await?;
    let mut reply = Reply { status: 0, url: String::new(), rate: None, etag: None, body: String::new() };
    for chunk in heard.take()? {
        match chunk {
            Chunk::Head { status, url, headers, not_modified, validators, .. } => {
                let header = |wanted: &str| {
                    headers.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted))?.1.parse::<u64>().ok()
                };
                reply.rate = header("x-ratelimit-remaining")
                    .zip(header("x-ratelimit-reset"))
                    .map(|(remaining, reset)| Rate { remaining, reset_ms: reset.saturating_mul(1_000) });
                reply.status = if not_modified { 304 } else { status };
                reply.url = url;
                reply.etag = validators.etag;
            }
            Chunk::Text { text, .. } => reply.body.push_str(&text),
            _ => {}
        }
    }
    Ok(reply)
}

#[derive(Deserialize)]
struct Said {
    message: String,
}

fn problem(reply: &Reply) -> Problem {
    if reply.status == 404 {
        return Problem::Missing;
    }
    if matches!(reply.status, 403 | 429) && reply.rate.is_some_and(|rate| rate.remaining == 0) {
        return Problem::Rate;
    }
    let said = serde_json::from_str::<Said>(&reply.body).ok().map(|said| said.message.trim().to_owned());
    Problem::Other(said.filter(|message| !message.is_empty()).unwrap_or_else(|| format!("HTTP {}", reply.status)))
}

pub async fn issues(net: Arc<dyn Net>, query: Query, key: String) -> Answer {
    let Query { repo, sort, labels, etag, include_pulls } = query;
    let mut answer = Answer { repo, key, rate: None, outcome: Outcome::Unchanged };
    let first = issues_url(&answer.repo, &sort, &labels, 1);
    let reply = match get(&net, first.clone(), etag.clone()).await {
        Ok(reply) => reply,
        Err(failure) => {
            answer.outcome = Outcome::Failed(Problem::Other(failure.message));
            return answer;
        }
    };
    answer.rate = reply.rate;
    if reply.status == 304 {
        return answer;
    }
    let Some(page) = (reply.status / 100 == 2).then(|| read_page(&reply.body)).flatten() else {
        answer.outcome = Outcome::Failed(problem(&reply));
        return answer;
    };
    let moved_to = if reply.url == first { None } else { page.repo };
    let mut listed = page.issues;
    let mut last = listed.len();
    let mut paged = false;
    for number in 2..=MAX_PAGES {
        let only_pulls = !include_pulls && listed.iter().all(|issue| issue.pull);
        if !only_pulls || last < FETCH_PAGE || answer.rate.is_some_and(|rate| rate.remaining == 0) {
            break;
        }
        paged = true;
        let Ok(next) = get(&net, issues_url(&answer.repo, &sort, &labels, number), None).await else {
            break;
        };
        answer.rate = next.rate.or(answer.rate);
        let Some(page) = (next.status / 100 == 2).then(|| read_page(&next.body)).flatten() else {
            break;
        };
        last = page.issues.len();
        listed.extend(page.issues);
    }
    let etag = if paged { None } else { reply.etag.or(etag) };
    answer.outcome = Outcome::Fetched { issues: listed, more: last >= FETCH_PAGE, etag, moved_to };
    answer
}

#[derive(Deserialize)]
struct Info {
    full_name: String,
}

pub async fn find(net: Arc<dyn Net>, repo: String) -> Result<String, Problem> {
    let url = format!("https://api.github.com/repos/{repo}");
    let reply = get(&net, url, None).await.map_err(|failure| Problem::Other(failure.message))?;
    if reply.status / 100 != 2 {
        return Err(problem(&reply));
    }
    let info = serde_json::from_str::<Info>(&reply.body).ok().and_then(|info| parse_repo(&info.full_name));
    Ok(info.unwrap_or(repo))
}
