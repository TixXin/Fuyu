use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::Wait;
use fuyu_system_data::fs::{Kind, MAX_STAT, Stat, State};
use fuyu_system_machine::process::{Output, Run};

use crate::model::{Hit, es_args, es_terms, hits_of, mdfind_args};
use crate::tools::{Services, Tools, Wanted, discover, known};

const NOT_RUNNING: i32 = 8;
const MOST_SAID: usize = 400;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Ok,
    NoEverything,
    NoEs,
    NotRunning,
    Unsupported,
    Timeout,
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Home,
    Common,
    All,
}

impl Scope {
    pub fn of(name: &str) -> Self {
        match name {
            "common" => Self::Common,
            "all" => Self::All,
            _ => Self::Home,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Ask {
    pub query: String,
    pub limit: usize,
    pub timeout_ms: u64,
    pub after_ms: u64,
    pub system: String,
    pub scope: Scope,
    pub wanted: Wanted,
}

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub query: String,
    pub status: Status,
    pub hits: Vec<Hit>,
    pub more: bool,
    pub tools: Option<Tools>,
}

fn run(program: String, args: Vec<String>, timeout_ms: u64) -> Run {
    Run { program, args, timeout_ms: Some(timeout_ms), ..Run::default() }
}

fn failed(failure: &Failure) -> Status {
    if failure.code == Failure::TIMEOUT { Status::Timeout } else { Status::Failed(failure.message.clone()) }
}

fn said(output: &Output, tool: &str, code: i32) -> Status {
    let words: String = output.stderr.trim().chars().take(MOST_SAID).collect();
    Status::Failed(if words.is_empty() { format!("{tool} exit {code}") } else { words })
}

async fn everything(services: &Services, ask: &Ask, tools: Option<Tools>, found: &mut Found) {
    let terms = es_terms(&ask.query);
    if terms.is_empty() {
        found.tools = tools;
        return;
    }
    let tools = match tools {
        Some(tools) => tools,
        None => discover(services, &ask.wanted).await,
    };
    let args = es_args(terms, ask.limit);
    let mut programs = tools.es_found.clone();
    programs.push("es.exe".into());
    let installed = tools.everything.path.is_some();
    found.status = if installed { Status::NoEs } else { Status::NoEverything };
    for program in programs {
        match services.process.run(Caller::default(), run(program, args.clone(), ask.timeout_ms)).await {
            Err(failure) if failure.code == Failure::NOT_FOUND => continue,
            Err(failure) => found.status = failed(&failure),
            Ok(output) => match output.code {
                Some(NOT_RUNNING) => found.status = Status::NotRunning,
                Some(code) if code != 0 => found.status = said(&output, "es.exe", code),
                _ => {
                    found.status = Status::Ok;
                    (found.hits, found.more) = hits_of(&output.stdout, output.truncated, true, ask.limit);
                }
            },
        }
        break;
    }
    found.tools = Some(tools);
}

async fn spotlight(services: &Services, ask: &Ask, found: &mut Found) {
    let only_in = match ask.scope {
        Scope::All => Vec::new(),
        Scope::Home => known(services).await.home.into_iter().collect(),
        Scope::Common => {
            let dirs = known(services).await;
            let paths: Vec<String> = [dirs.desktop, dirs.downloads, dirs.documents].into_iter().flatten().collect();
            let there = services.fs.stat(Caller::default(), Stat { paths: paths.clone() }).await.unwrap_or_default();
            let kept: Vec<String> = paths.into_iter().zip(there).filter(|(_, status)| status.state == State::Present).map(|(path, _)| path).collect();
            if kept.is_empty() { dirs.home.into_iter().collect() } else { kept }
        }
    };
    let request = run("mdfind".into(), mdfind_args(&ask.query, &only_in), ask.timeout_ms);
    match services.process.run(Caller::default(), request).await {
        Err(failure) if failure.code == Failure::NOT_FOUND => found.status = Status::Unsupported,
        Err(failure) => found.status = failed(&failure),
        Ok(output) => match output.code {
            Some(code) if code != 0 && !output.truncated => found.status = said(&output, "mdfind", code),
            _ => (found.hits, found.more) = hits_of(&output.stdout, output.truncated, false, ask.limit),
        },
    }
}

pub async fn look_at(services: &Services, hits: Vec<Hit>) -> Vec<Hit> {
    if hits.is_empty() {
        return hits;
    }
    let paths = hits.iter().take(MAX_STAT).map(|hit| hit.path.clone()).collect();
    let Ok(statuses) = services.fs.stat(Caller::default(), Stat { paths }).await else { return hits };
    let mut statuses = statuses.into_iter();
    hits.into_iter()
        .filter_map(|mut hit| match statuses.next() {
            Some(status) if status.state == State::Missing => None,
            Some(status) => {
                hit.dir = status.kind == Some(Kind::Dir);
                Some(hit)
            }
            None => Some(hit),
        })
        .collect()
}

pub async fn search(services: Services, ask: Ask, tools: Option<Tools>) -> Found {
    if ask.after_ms > 0 {
        let wait = Wait { millis: ask.after_ms };
        if let Err(failure) = services.timer.wait(Caller::default(), wait).await {
            eprintln!("could not wait: {failure}");
        }
    }
    let mut found = Found { query: ask.query.clone(), ..Found::default() };
    match ask.system.as_str() {
        "windows" => everything(&services, &ask, tools, &mut found).await,
        "macos" => spotlight(&services, &ask, &mut found).await,
        _ => found.status = Status::Unsupported,
    }
    found.hits = look_at(&services, std::mem::take(&mut found.hits)).await;
    found
}
