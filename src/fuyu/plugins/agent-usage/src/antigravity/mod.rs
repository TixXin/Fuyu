pub mod login;
pub mod parse;
pub mod server;

use fuyu_contracts_ai::usage::{Problem, Source, Usage};
use serde::{Deserialize, Serialize};

use crate::{
    host::{Facts, Host, join, proxy_url},
    pace::{HOUR, MINUTE},
};

const CACHE: i64 = MINUTE;
const REFRESH_GAP: i64 = 10_000;
const AGY_GAP: i64 = 15 * MINUTE;
const AGY_MAX: i64 = 2 * HOUR;
const AGY_KEPT: i64 = HOUR;

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir_setting: String,
    pub proxy_setting: String,
    pub manual: bool,
    pub now: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Agy {
    tried_ms: i64,
    failures: u32,
    answer: Option<Usage>,
}

impl Agy {
    pub fn due(&self, now: i64, manual: bool) -> bool {
        let doublings = self.failures.saturating_sub(1).min(3);
        let gap = if manual {
            MINUTE
        } else {
            (AGY_GAP << doublings).min(AGY_MAX)
        };
        now - self.tried_ms >= gap
    }

    pub fn settle(&mut self, now: i64, answer: Option<Usage>) {
        self.tried_ms = now;
        if let Some(answer) = answer {
            self.failures = 0;
            self.answer = Some(Usage {
                updated_ms: Some(now),
                source: Source::AntigravityCloud,
                ..answer
            });
            return;
        }
        self.failures = self.failures.saturating_add(1);
        if self
            .answer
            .as_ref()
            .and_then(|answer| answer.updated_ms)
            .is_some_and(|at| now - at >= AGY_KEPT)
        {
            self.answer = None;
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub usage: Option<Usage>,
    asked_ms: i64,
    stamps: Vec<Option<(u64, Option<i64>)>>,
    agy: Agy,
    #[serde(skip)]
    pub week_wanted: bool,
}

fn credential_problem(problem: Problem) -> bool {
    matches!(
        problem,
        Problem::NoCredentials
            | Problem::TokenExpired
            | Problem::LoginRequired
            | Problem::Forbidden
    )
}

fn proxy(facts: &Facts, setting: &str) -> Option<String> {
    proxy_url(setting).or_else(|| facts.system_proxy.clone())
}

async fn running(host: &Host, facts: &Facts, dir: &str, now: i64) -> (Option<Usage>, bool) {
    let mut changed = false;
    for found in server::discover(host, facts, dir).await {
        for &port in found.ports() {
            match server::query(host, &found, port, now).await {
                Ok(Some(usage)) => {
                    return (
                        Some(Usage {
                            updated_ms: Some(now),
                            source: Source::Antigravity,
                            ..usage
                        }),
                        false,
                    );
                }
                Ok(None) => {}
                Err(server::Unknown) => changed = true,
            }
        }
    }
    (None, changed)
}

async fn fetch(
    host: &Host,
    facts: &Facts,
    dir: &str,
    now: i64,
) -> Result<Usage, (Source, Problem)> {
    let (found, changed) = running(host, facts, dir, now).await;
    if let Some(found) = found {
        return Ok(found);
    }
    match login::cloud(host, dir, now).await {
        Ok(usage) => Ok(Usage {
            updated_ms: Some(now),
            source: Source::AntigravityCloud,
            ..usage
        }),
        Err(Problem::NoCredentials | Problem::TokenExpired) if changed => {
            Err((Source::Antigravity, Problem::EndpointChanged))
        }
        Err(problem @ (Problem::NoCredentials | Problem::TokenExpired)) => {
            Err((Source::Antigravity, problem))
        }
        Err(problem) => Err((Source::AntigravityCloud, problem)),
    }
}

pub async fn read(host: Host, facts: Facts, options: Options, mut state: State) -> State {
    state.week_wanted = false;
    let dir = facts.folder(&options.dir_setting, "", ".gemini");
    if !host.is_dir(&dir).await {
        return State::default();
    }
    let mut stamps = Vec::new();
    for name in login::TOKEN_FILES {
        stamps.push(
            host.stat(&join(&dir, name))
                .await
                .map(|status| (status.size, status.modified_ms)),
        );
    }
    let gap = if options.manual { REFRESH_GAP } else { CACHE };
    if options.now - state.asked_ms < gap && stamps == state.stamps {
        return state;
    }
    let signed_in_to_agy = host.is_file(&join(&dir, login::CLI_TOKEN)).await;
    let mut fetched = fetch(&host, &facts, &dir, options.now).await;
    if matches!(fetched, Err((_, problem)) if credential_problem(problem)) && signed_in_to_agy {
        if state.agy.due(options.now, options.manual) {
            let answer = login::agy(
                &host,
                &facts,
                proxy(&facts, &options.proxy_setting),
                options.now,
            )
            .await;
            state.agy.settle(options.now, answer);
        }
        if let Some(answer) = state.agy.answer.clone() {
            fetched = Ok(answer);
        }
    }
    state.usage = match fetched {
        Ok(mut usage) => {
            if usage.source == Source::AntigravityCloud
                && usage.seven_day.is_none()
                && signed_in_to_agy
            {
                usage.seven_day = state
                    .agy
                    .answer
                    .as_ref()
                    .and_then(|answer| answer.seven_day.clone());
                state.week_wanted = state.agy.due(options.now, options.manual);
            }
            Some(usage)
        }
        Err((source, problem)) => {
            let previous = state.usage.take().filter(|_| !credential_problem(problem));
            let base = previous.unwrap_or_else(|| Usage {
                source,
                ..Usage::default()
            });
            Some(Usage {
                problem: Some(problem),
                ..base
            })
        }
    };
    state.asked_ms = options.now;
    state.stamps = stamps;
    state
}

pub async fn week(host: Host, facts: Facts, options: Options, mut state: State) -> State {
    state.week_wanted = false;
    let answer = login::agy(
        &host,
        &facts,
        proxy(&facts, &options.proxy_setting),
        options.now,
    )
    .await;
    state.agy.settle(options.now, answer);
    let week = state
        .agy
        .answer
        .as_ref()
        .and_then(|answer| answer.seven_day.clone());
    if let Some(usage) = state.usage.as_mut().filter(|usage| {
        usage.source == Source::AntigravityCloud
            && usage.problem.is_none()
            && usage.seven_day.is_none()
    }) {
        usage.seven_day = week;
    }
    state
}
