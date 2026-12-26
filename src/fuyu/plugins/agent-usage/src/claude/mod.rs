pub mod api;
pub mod cli;
pub mod desktop;
pub mod local;
pub mod magpie;

use fuyu_contracts_ai::usage::{Problem, Source, Usage};
use serde::{Deserialize, Serialize};

use crate::{
    host::{Facts, Host, join, unusable_proxy},
    pace::{HOUR, MINUTE, Pace},
    parse,
};

const FALLBACK_GAP: i64 = 15 * MINUTE;
const FALLBACK_MAX: i64 = 2 * HOUR;
const MAGPIE_GAP: i64 = MINUTE;
const MAGPIE_MISSING_GAP: i64 = 10 * MINUTE;

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir_setting: String,
    pub proxy_setting: String,
    pub ask_when_stale: bool,
    pub ask_anthropic: bool,
    pub interval_ms: i64,
    pub manual: bool,
    pub now: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Login {
    credentials_changed: Option<(u64, Option<i64>)>,
    account: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub usage: Option<Usage>,
    api: Option<Usage>,
    api_problem: Option<Problem>,
    direct: bool,
    pub(crate) pace: Pace,
    magpie: Option<Usage>,
    magpie_next_ms: i64,
    magpie_asked_ms: i64,
    login: Login,
    profile: local::Profile,
    pub keychain: bool,
}

fn credential_problem(problem: Option<Problem>) -> bool {
    matches!(
        problem,
        Some(
            Problem::NoCredentials
                | Problem::TokenExpired
                | Problem::LoginRequired
                | Problem::Forbidden
        )
    )
}

fn local_problem(problem: Problem) -> bool {
    matches!(
        problem,
        Problem::NoCredentials | Problem::TokenExpired | Problem::NoProxy
    )
}

pub fn needs_fallback(usage: Option<&Usage>, now: i64) -> bool {
    let Some(usage) = usage else { return true };
    let recent = usage.updated_ms.is_some_and(|at| now - at < desktop::FRESH);
    let windows = [&usage.five_hour, &usage.seven_day]
        .into_iter()
        .flatten()
        .chain(&usage.models);
    let live = windows
        .into_iter()
        .any(|window| window.resets_at_ms.is_none_or(|reset| reset > now));
    !(recent && live)
}

pub fn merge(local: Option<Usage>, api: Option<&Usage>, problem: Option<Problem>) -> Option<Usage> {
    if api.is_none() && problem.is_none() {
        return local;
    }
    let api_at = api.and_then(|api| api.updated_ms);
    let newer = api_at.is_some_and(|at| {
        local
            .as_ref()
            .is_none_or(|local| local.updated_ms.is_none_or(|known| at >= known))
    });
    let mut usage = local.unwrap_or_default();
    if let Some(api) = api {
        if newer {
            usage.updated_ms = api_at;
            usage.five_hour = api.five_hour.clone();
            usage.seven_day = api.seven_day.clone();
            usage.models.clear();
            usage.source = Source::Api;
        }
        if !api.reset_credits.is_empty() {
            usage.reset_credits = api.reset_credits.clone();
        }
    }
    usage.problem = problem;
    Some(usage)
}

async fn ask(
    host: &Host,
    facts: &Facts,
    dir: &str,
    options: &Options,
) -> Result<api::Limits, api::Failed> {
    if unusable_proxy(&options.proxy_setting) {
        return Err(Problem::NoProxy.into());
    }
    let proxy = facts.proxy(&options.proxy_setting);
    let chosen = !options.dir_setting.trim().is_empty() || dir != join(&facts.home, ".claude");
    let config_dir = chosen.then_some(dir);
    let env = cli::environment(proxy.as_deref(), config_dir);
    let cli = match cli::fetch(host, facts, env).await {
        Some(Ok(limits)) => return Ok(limits),
        other => other.and_then(Result::err),
    };
    if cli.is_none() && !host.is_file(&api::credentials_path(dir)).await {
        return Err(Problem::NoCredentials.into());
    }
    match (api::fetch(host, dir, proxy.as_deref(), options.now).await, cli) {
        (Ok(limits), _) => Ok(limits),
        (Err(failed), Some(cli)) if local_problem(failed.problem) => Err(cli.into()),
        (Err(failed), _) => Err(failed),
    }
}

impl State {
    fn settle(&mut self, result: Result<api::Limits, api::Failed>, options: &Options) {
        let now = options.now;
        match result {
            Ok(limits) => {
                self.pace.worked(
                    now,
                    if self.direct {
                        options.interval_ms
                    } else {
                        FALLBACK_GAP
                    },
                );
                self.api_problem = None;
                self.api = Some(Usage {
                    updated_ms: Some(now),
                    five_hour: limits.five_hour,
                    seven_day: limits.seven_day,
                    reset_credits: limits.reset_credits,
                    source: Source::Api,
                    ..Usage::default()
                });
            }
            Err(failed) => {
                if self.direct {
                    let max = HOUR.max(options.interval_ms);
                    let backoff = options
                        .interval_ms
                        .saturating_mul(1 << (self.pace.failures + 1).min(4))
                        .min(max);
                    let wait = failed
                        .retry_after_ms
                        .map_or(backoff, |after| after.max(options.interval_ms));
                    self.pace.failed(now, wait);
                    self.pace.hold_ms = failed.retry_after_ms.map_or(0, |after| now + after);
                    if local_problem(failed.problem) {
                        self.pace.failures = 0;
                    }
                } else {
                    let backoff = self.pace.doubled(FALLBACK_GAP, 3, FALLBACK_MAX);
                    let wait = failed
                        .retry_after_ms
                        .map_or(backoff, |after| after.clamp(FALLBACK_GAP, FALLBACK_MAX));
                    self.pace.failed(now, wait);
                }
                self.api_problem = Some(failed.problem);
            }
        }
    }

    async fn magpie(&mut self, host: &Host, facts: &Facts, dir: &str, options: &Options) {
        let Some(gateway) = magpie::gateway(host, facts, dir).await else {
            self.magpie = None;
            return;
        };
        let again = options.manual && options.now - self.magpie_asked_ms >= MINUTE / 6;
        if options.now < self.magpie_next_ms && !again {
            return;
        }
        self.magpie_asked_ms = options.now;
        let (usage, gap) = match magpie::quotas(host, &gateway, options.now).await {
            magpie::Quotas::Found(usage) => (Some(*usage), MAGPIE_GAP),
            magpie::Quotas::None => (None, MAGPIE_GAP),
            magpie::Quotas::Unsupported => (None, MAGPIE_MISSING_GAP),
        };
        self.magpie = usage;
        self.magpie_next_ms = options.now + gap;
    }
}

pub async fn read(host: Host, facts: Facts, options: Options, mut state: State) -> State {
    let dir = facts.folder(&options.dir_setting, "CLAUDE_CONFIG_DIR", ".claude");
    let from_env =
        !options.dir_setting.trim().is_empty() || facts.var("CLAUDE_CONFIG_DIR").is_some();
    let config = join(if from_env { &dir } else { &facts.home }, ".claude.json");
    state.profile = local::read_profile(&host, &config, std::mem::take(&mut state.profile)).await;
    state.magpie(&host, &facts, &dir, &options).await;
    let local = match &state.magpie {
        Some(magpie) => Some(magpie.clone()),
        None => parse::newest(
            local::hud(&host, &facts, &dir).await,
            state.profile.usage.clone(),
        ),
    };

    if state.direct != options.ask_anthropic {
        state.direct = options.ask_anthropic;
        state.pace = Pace::default();
        state.api_problem = None;
    }
    if state.api.is_some() && state.login.account != state.profile.account {
        state.api = None;
        state.pace = Pace::default();
    }
    let stale = needs_fallback(local.as_ref(), options.now);
    let credentials = host.stat(&api::credentials_path(&dir)).await;
    state.keychain = facts.mac && credentials.is_none();
    let login = Login {
        credentials_changed: credentials.map(|status| (status.size, status.modified_ms)),
        account: state.profile.account.clone(),
    };
    let signed_in_again = login != state.login && credential_problem(state.api_problem);
    if signed_in_again {
        state.pace = Pace::default();
    }
    let wanted = options.ask_anthropic || (options.ask_when_stale && (stale || options.manual));
    if wanted && state.pace.due(options.now, options.manual) {
        state.login = login;
        let result = if options.ask_anthropic && !state.keychain {
            if unusable_proxy(&options.proxy_setting) {
                Err(Problem::NoProxy.into())
            } else {
                let proxy = facts.proxy(&options.proxy_setting);
                api::fetch(&host, &dir, proxy.as_deref(), options.now).await
            }
        } else {
            ask(&host, &facts, &dir, &options).await
        };
        state.settle(result, &options);
    }
    let asked = options.ask_anthropic || options.ask_when_stale;
    let api = state.api.as_ref().filter(|_| asked);
    let problem = state
        .api_problem
        .filter(|_| options.ask_anthropic || (options.ask_when_stale && stale));
    let merged = merge(local, api, problem);
    let magpie = merged
        .as_ref()
        .is_some_and(|usage| usage.source == Source::Magpie);
    state.usage = if !magpie && needs_fallback(merged.as_ref(), options.now) {
        let organization = state.profile.organization.clone();
        let sample = desktop::read(&host, &facts, organization.as_deref(), options.now).await;
        desktop::fill_in(merged, sample, options.now)
    } else {
        merged
    };
    state
}
