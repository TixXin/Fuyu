use crate::services::Secrets;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use fuyu_contracts_ai::usage::{Problem, Source, Usage};
use fuyu_plugin::api::Caller;
use fuyu_system_machine::secrets::List;
use fuyu_system_net::net::{ProxyChoice, Request, SecretHeader};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    host::{Facts, Host, Secret, join},
    http,
    pace::{HOUR, MINUTE, Pace},
    parse,
};

pub const MAX_KEY: usize = 512;

const TTL: i64 = MINUTE;
const MANUAL_GAP: i64 = MINUTE / 6;
const NO_KEY_GAP: i64 = 5 * MINUTE;
const TIMEOUT_MS: u32 = 15_000;
const SETTINGS_LIMIT: u64 = 1024 * 1024;
const WEEKLY_AFTER: i64 = 12 * HOUR;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    Glm,
    Zai,
    Kimi,
}

impl Plan {
    pub fn id(self) -> &'static str {
        match self {
            Self::Glm | Self::Zai => "glm",
            Self::Kimi => "kimi",
        }
    }

    fn address(self) -> &'static str {
        match self {
            Self::Glm => "open.bigmodel.cn",
            Self::Zai => "api.z.ai",
            Self::Kimi => "api.kimi.com",
        }
    }

    fn url(self) -> String {
        let path = match self {
            Self::Glm | Self::Zai => "/api/monitor/usage/quota/limit",
            Self::Kimi => "/coding/v1/usages",
        };
        format!("https://{}{path}", self.address())
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Glm | Self::Zai => "",
            Self::Kimi => "Bearer ",
        }
    }

    fn source(self) -> Source {
        match self {
            Self::Glm | Self::Zai => Source::Glm,
            Self::Kimi => Source::Kimi,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub plan: Plan,
    pub dir_setting: String,
    pub manual: bool,
    pub now: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub usage: Option<Usage>,
    pub saved: bool,
    pub(crate) pace: Pace,
    #[serde(skip)]
    key: Option<u64>,
}

impl State {
    fn without_a_key(&self) -> bool {
        self.usage
            .as_ref()
            .is_some_and(|usage| usage.problem == Some(Problem::NoCredentials))
    }

    fn waiting_for_a_key(&self, now: i64, manual: bool) -> bool {
        self.without_a_key()
            && if manual {
                now - self.pace.tried_ms < MANUAL_GAP
            } else {
                now < self.pace.next_ms
            }
    }

    pub(crate) fn look_again_at_once(&mut self) {
        if self.without_a_key() {
            self.pace = Pace::default();
        }
    }
}

enum Key {
    Saved,
    Configured(Secret, Plan),
}

fn host_is(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
}

pub fn route(base_url: &str, chosen: Plan) -> Option<Plan> {
    let rest = base_url.trim().strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains(['@', '\\']) {
        return None;
    }
    let host = authority.split(':').next()?.to_ascii_lowercase();
    match chosen {
        Plan::Glm | Plan::Zai if host_is(&host, "bigmodel.cn") => Some(Plan::Glm),
        Plan::Glm | Plan::Zai if host_is(&host, "z.ai") => Some(Plan::Zai),
        Plan::Kimi if host_is(&host, "kimi.com") || host_is(&host, "moonshot.cn") => {
            Some(Plan::Kimi)
        }
        _ => None,
    }
}

fn configured_from_settings(text: &str, chosen: Plan) -> Option<(Secret, Plan)> {
    let settings: Value = serde_json::from_str(text).ok()?;
    let env = &settings["env"];
    let plan = route(env["ANTHROPIC_BASE_URL"].as_str()?, chosen)?;
    let key = parse::text(&env["ANTHROPIC_AUTH_TOKEN"])
        .or_else(|| parse::text(&env["ANTHROPIC_API_KEY"]))?;
    let key = Secret::new(&key).filter(|secret| secret.len() <= MAX_KEY)?;
    Some((key, plan))
}

fn configured_from_env(facts: &Facts, chosen: Plan) -> Option<(Secret, Plan)> {
    let plan = route(facts.var("ANTHROPIC_BASE_URL")?, chosen)?;
    let key = facts
        .anthropic_token()
        .filter(|secret| secret.len() <= MAX_KEY)?
        .clone();
    Some((key, plan))
}

async fn configured(host: &Host, facts: &Facts, dir: &str, chosen: Plan) -> Option<(Secret, Plan)> {
    let from_settings = match host.text(&join(dir, "settings.json"), SETTINGS_LIMIT).await {
        Some(text) => configured_from_settings(&text, chosen),
        None => None,
    };
    from_settings.or_else(|| configured_from_env(facts, chosen))
}

fn print(plan: Plan, header: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    plan.url().hash(&mut hasher);
    header.hash(&mut hasher);
    hasher.finish()
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|number| number.is_finite())
}

fn integer(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn keep_tightest(slot: &mut Option<fuyu_contracts_ai::usage::Window>, used: f64, at: Option<i64>) {
    if slot.as_ref().is_none_or(|known| used > known.used) {
        *slot = Some(parse::window("", used, at));
    }
}

pub fn glm(text: &str, now: i64) -> Result<Usage, Problem> {
    let answer: Value = serde_json::from_str(text).map_err(|_| Problem::InvalidResponse)?;
    let code = integer(&answer["code"]);
    if answer["success"] == false || code.is_some_and(|code| code != 200 && code != 0) {
        return Err(Problem::Forbidden);
    }
    let limits = answer["data"]["limits"]
        .as_array()
        .ok_or(Problem::InvalidResponse)?;
    let mut usage = Usage {
        plan: parse::capitalized(&answer["data"]["level"])
            .map(|level| format!("GLM Coding {level}")),
        ..Usage::default()
    };
    for limit in limits {
        let Some(used) = number(&limit["percentage"]) else {
            continue;
        };
        let used = if used > 0.0 && used < 1.0 {
            used * 100.0
        } else {
            used
        };
        let used = used.clamp(0.0, 100.0);
        let at = integer(&limit["nextResetTime"]).filter(|at| *at > 0);
        let weekly = at.is_some_and(|at| at.saturating_sub(now) > WEEKLY_AFTER);
        match (limit["type"].as_str(), integer(&limit["unit"])) {
            (Some("TOKENS_LIMIT" | "CREDIT_LIMIT"), Some(3)) => {
                keep_tightest(&mut usage.five_hour, used, at);
            }
            (Some("TOKENS_LIMIT" | "CREDIT_LIMIT"), Some(6)) => {
                keep_tightest(&mut usage.seven_day, used, at);
            }
            (Some("TOKENS_LIMIT" | "CREDIT_LIMIT"), None) if weekly => {
                keep_tightest(&mut usage.seven_day, used, at);
            }
            (Some("TOKENS_LIMIT" | "CREDIT_LIMIT"), None) => {
                keep_tightest(&mut usage.five_hour, used, at);
            }
            (Some("TIME_LIMIT"), Some(5)) => {
                usage.models.push(parse::window("mcpMonth", used, at));
            }
            _ => {}
        }
    }
    Ok(usage)
}

fn counted(detail: &Value) -> Option<f64> {
    let limit = number(&detail["limit"]).filter(|limit| *limit > 0.0)?;
    let used = number(&detail["used"]).or_else(|| Some(limit - number(&detail["remaining"])?))?;
    Some((used / limit * 100.0).clamp(0.0, 100.0))
}

pub fn kimi(text: &str) -> Result<Usage, Problem> {
    let answer: Value = serde_json::from_str(text).map_err(|_| Problem::InvalidResponse)?;
    let mut usage = Usage::default();
    let usages = &answer["usages"];
    if usages.is_object() {
        let quota = |key: &str, name: &str| {
            let ratio = number(&usages[key]["used_ratio"])?;
            let used = (ratio * 100.0).ceil().clamp(0.0, 100.0);
            let at = usages[key]["reset_time"].as_str().and_then(parse::iso_ms);
            Some(parse::window(name, used, at))
        };
        usage.five_hour = quota("limit_5h", "");
        usage.seven_day = quota("limit_7d", "");
        usage.models.extend(quota("limit_month_total", "month"));
    } else {
        let reset = |detail: &Value| detail["resetTime"].as_str().and_then(parse::iso_ms);
        let whole = &answer["usage"];
        usage.seven_day = counted(whole).map(|used| parse::window("", used, reset(whole)));
        for limit in answer["limits"].as_array().into_iter().flatten() {
            let window = &limit["window"];
            let five = window["timeUnit"] == "TIME_UNIT_MINUTE"
                && number(&window["duration"]) == Some(300.0);
            let detail = &limit["detail"];
            if let Some(used) = counted(detail).filter(|_| five) {
                usage.five_hour = Some(parse::window("", used, reset(detail)));
            }
        }
    }
    parse::has_windows(&usage)
        .then_some(usage)
        .ok_or(Problem::InvalidResponse)
}

async fn ask(host: &Host, plan: Plan, key: Key, now: i64) -> Result<Usage, Problem> {
    let mut headers = vec![("Accept".to_owned(), "application/json".to_owned())];
    let (plan, saved) = match key {
        Key::Saved => (plan, true),
        Key::Configured(key, routed) => {
            headers.push(key.header("Authorization", routed.prefix()));
            (routed, false)
        }
    };
    let mut request = Request {
        proxy: ProxyChoice::Direct,
        ..http::get(plan.url(), headers, TIMEOUT_MS)
    };
    if saved {
        request.secret_headers = vec![SecretHeader {
            name: "Authorization".to_owned(),
            secret: plan.id().to_owned(),
            host: plan.address().to_owned(),
            prefix: plan.prefix().to_owned(),
        }];
    }
    let answer = http::send(host.net.as_ref(), request)
        .await
        .ok_or(Problem::Network)?;
    match answer.status {
        200..=299 => {}
        401 => return Err(Problem::LoginRequired),
        403 | 404 => return Err(Problem::Forbidden),
        429 => return Err(Problem::RateLimited),
        _ => return Err(Problem::Http),
    }
    let found = match plan {
        Plan::Glm | Plan::Zai => glm(&answer.body, now),
        Plan::Kimi => kimi(&answer.body),
    }?;
    Ok(Usage {
        updated_ms: Some(now),
        source: plan.source(),
        ..found
    })
}

fn missing(plan: Plan, problem: Problem) -> Usage {
    Usage {
        source: plan.source(),
        problem: Some(problem),
        ..Usage::default()
    }
}

pub async fn read(
    host: Host,
    secrets: Arc<dyn Secrets>,
    facts: Facts,
    options: Options,
    mut state: State,
) -> State {
    let plan = options.plan;
    if state.waiting_for_a_key(options.now, options.manual) {
        return state;
    }
    let Ok(names) = secrets.list(Caller::default(), List::default()).await else {
        return state;
    };
    state.saved = names.names.iter().any(|name| name == plan.id());
    let dir = facts.folder(&options.dir_setting, "CLAUDE_CONFIG_DIR", ".claude");
    let key = if state.saved {
        Some((Key::Saved, print(plan, "")))
    } else {
        let found = configured(&host, &facts, &dir, plan).await;
        found.map(|(key, routed)| {
            let print = print(routed, &key.header("Authorization", "").1);
            (Key::Configured(key, routed), print)
        })
    };
    let Some((key, print)) = key else {
        state.usage = Some(missing(plan, Problem::NoCredentials));
        state.key = None;
        state.pace.worked(options.now, NO_KEY_GAP);
        return state;
    };
    if state.key.replace(print).is_some_and(|known| known != print) {
        state.usage = None;
        state.pace = Pace::default();
    }
    let had_none = state
        .usage
        .as_ref()
        .is_some_and(|usage| usage.problem == Some(Problem::NoCredentials));
    let due = if options.manual {
        options.now - state.pace.tried_ms >= MANUAL_GAP
    } else {
        had_none || options.now >= state.pace.next_ms
    };
    if !due {
        return state;
    }
    match ask(&host, plan, key, options.now).await {
        Ok(usage) => state.usage = Some(usage),
        Err(problem @ (Problem::LoginRequired | Problem::Forbidden)) => {
            state.usage = Some(missing(plan, problem));
        }
        Err(problem) => {
            let mut usage = state.usage.take().unwrap_or_else(|| missing(plan, problem));
            usage.problem = Some(problem);
            state.usage = Some(usage);
        }
    }
    state.pace.worked(options.now, TTL);
    state
}
