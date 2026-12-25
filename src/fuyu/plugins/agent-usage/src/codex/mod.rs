pub mod account;
pub mod local;

use fuyu_contracts_ai::usage::{Problem, Source, Usage};
use serde::{Deserialize, Serialize};

use crate::{
    host::{Facts, Host},
    pace::{MINUTE, Pace},
};

const TTL: i64 = 5 * MINUTE;
const BACKOFF: i64 = 15 * MINUTE;

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir_setting: String,
    pub official: bool,
    pub manual: bool,
    pub now: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub usage: Option<Usage>,
    account: Option<Usage>,
    pub(crate) pace: Pace,
    login: Option<(u64, Option<i64>)>,
    pub unreadable_config: bool,
}

pub async fn read(host: Host, facts: Facts, options: Options, mut state: State) -> State {
    let dir = facts.folder(&options.dir_setting, "CODEX_HOME", ".codex");
    let local = local::read(&host, &dir).await;
    state.unreadable_config = false;
    if !options.official {
        state.account = None;
        state.usage = local;
        return state;
    }
    let login = host
        .stat(&account::path(&dir))
        .await
        .map(|status| (status.size, status.modified_ms));
    if login != state.login {
        state.pace = Pace::default();
        state.account = None;
        state.login = login;
    }
    let (base, unreadable) = account::address(&host, &dir).await;
    state.unreadable_config = unreadable && login.is_some();
    let Some(base) = base else {
        state.account = None;
        state.pace = Pace::default();
        state.usage = match login {
            Some(_) => Some(Usage {
                problem: Some(Problem::InsecureAddress),
                ..local.unwrap_or_else(|| Usage {
                    source: Source::Codex,
                    ..Usage::default()
                })
            }),
            None => local,
        };
        return state;
    };
    let due = if options.manual && state.pace.failures == 0 {
        options.now - state.pace.tried_ms >= MINUTE / 2
    } else {
        options.now >= state.pace.next_ms
    };
    if due {
        match account::read(&host, &dir, &base, options.now).await {
            Some(Ok(found)) => {
                state.account = Some(found);
                state.pace.worked(options.now, TTL);
            }
            Some(Err(account::Refused)) => state.pace.failed(options.now, BACKOFF),
            None => {
                state.account = None;
                state.pace = Pace::default();
            }
        }
    }
    state.usage = account::merge(local, state.account.clone());
    state
}
