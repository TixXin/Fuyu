//! `agent-usage/v1`: how much of each AI plan is used. No key or login of any account crosses
//! this contract.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "agent-usage/v1";

/// One limit that fills up and resets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Window {
    /// Empty for the main 5-hour and 7-day limits, otherwise which one it is, such as `month` or
    /// the name of a model.
    pub name: String,
    /// How much is used, from 0 to 100.
    pub used: f64,
    /// When it starts over, in milliseconds since 1970.
    pub resets_at_ms: Option<i64>,
}

impl Window {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Window {
    with_name => name: String,
    with_used => used: f64,
    with_resets_at_ms => resets_at_ms: Option<i64>,
});

/// Free resets the account still holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct ResetCredit {
    /// The vendor's id of it.
    pub id: String,
    /// How many are left.
    pub remaining: u32,
    /// How many there were.
    pub total: u32,
    /// When they run out, in milliseconds since 1970.
    pub expires_at_ms: Option<i64>,
    /// Where to use one.
    pub redeem_url: Option<String>,
}

impl ResetCredit {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(ResetCredit {
    with_id => id: String,
    with_remaining => remaining: u32,
    with_total => total: u32,
    with_expires_at_ms => expires_at_ms: Option<i64>,
    with_redeem_url => redeem_url: Option<String>,
});

/// Where the numbers were read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Source {
    /// The snapshot claude-hud keeps.
    #[default]
    Hud,
    /// The record the Claude desktop app keeps.
    ClaudeDesktop,
    /// Anthropic, asked directly, through Claude Code, or as Claude Code last cached it.
    Api,
    /// A local magpie gateway.
    Magpie,
    /// Codex: its session records or its account.
    Codex,
    /// The Antigravity language server running on this computer.
    Antigravity,
    /// Antigravity's service on the internet, or `agy`.
    AntigravityCloud,
    /// The GLM coding plan's own service, on either platform.
    Glm,
    /// The Kimi coding plan's own service.
    Kimi,
    /// Cursor's own service.
    Cursor,
    #[serde(other)]
    Unknown,
}

/// Why the numbers are missing or old.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Problem {
    /// Not signed in.
    NoCredentials,
    /// The saved login ran out; the vendor's own program renews it.
    TokenExpired,
    /// The vendor refused the login.
    LoginRequired,
    /// The account may not see this.
    Forbidden,
    /// The vendor asked to slow down.
    RateLimited,
    /// A proxy is needed and there is none.
    NoProxy,
    /// The vendor could not be reached.
    Network,
    /// The vendor answered with an error.
    Http,
    /// The answer made no sense.
    InvalidResponse,
    /// The vendor seems to have changed its interface.
    EndpointChanged,
    /// The address set for the vendor is neither `https` nor this computer, so
    /// nothing was sent.
    InsecureAddress,
    #[serde(other)]
    Unknown,
}

/// The usage of one account.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Usage {
    /// When the numbers were true, in milliseconds since 1970.
    pub updated_ms: Option<i64>,
    /// The short limit.
    pub five_hour: Option<Window>,
    /// The weekly limit.
    pub seven_day: Option<Window>,
    /// Every other limit.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub models: Vec<Window>,
    /// The name of the plan.
    pub plan: Option<String>,
    /// Where the numbers came from.
    pub source: Source,
    /// What went wrong on the last try; the numbers, if any, are from before.
    pub problem: Option<Problem>,
    /// Free resets still held.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub reset_credits: Vec<ResetCredit>,
}

impl Usage {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Usage {
    with_updated_ms => updated_ms: Option<i64>,
    with_five_hour => five_hour: Option<Window>,
    with_seven_day => seven_day: Option<Window>,
    with_models => models: Vec<Window>,
    with_plan => plan: Option<String>,
    with_source => source: Source,
    with_problem => problem: Option<Problem>,
    with_reset_credits => reset_credits: Vec<ResetCredit>,
});

/// One account and what it has used.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Account {
    /// The agent it belongs to, such as `claudeCode`, `codex`, `antigravity`, `glm`, `kimi` or
    /// `cursor`. More may be added.
    pub id: String,
    /// What it has used.
    pub usage: Usage,
}

impl Account {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Account { with_id => id: String, with_usage => usage: Usage });

/// Every account the user keeps on the island, in the order shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Report {
    /// 可读的账户。遇到没见过的来源也保留这一项。
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub accounts: Vec<Account>,
}

impl Report {
    pub const fn new(accounts: Vec<Account>) -> Self {
        Self { accounts }
    }
}

/// What to ask for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ask {
    /// Also look again now. The answer holds what is known; newer numbers arrive as `report`.
    pub refresh: bool,
}

impl Ask {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Ask { with_refresh => refresh: bool });

service! {
    /// How much of each AI plan is used.
    pub trait AgentUsage as AgentUsageV1 = "agent-usage/v1" {
        /// What is known now.
        async fn usage(Ask) -> Report;
        /// Every change of the numbers.
        state report -> Report;
    }
}
