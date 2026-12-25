//! `agent-usage/v1`: how much of each AI plan is used. No key or login of any account crosses
//! this contract.

use fuyu_api::service;
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};

/// The service name.
pub const SERVICE: &str = "agent-usage/v1";

/// One limit that fills up and resets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Window {
    /// Empty for the main 5-hour and 7-day limits, otherwise which one it is, such as `month` or
    /// the name of a model.
    pub name: String,
    /// How much is used, from 0 to 100.
    pub used: f64,
    /// When it starts over, in milliseconds since 1970.
    pub resets_at_ms: Option<i64>,
}

/// Free resets the account still holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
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

/// Where the numbers were read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
}

/// Why the numbers are missing or old.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
}

/// The usage of one account.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Usage {
    /// When the numbers were true, in milliseconds since 1970.
    pub updated_ms: Option<i64>,
    /// The short limit.
    pub five_hour: Option<Window>,
    /// The weekly limit.
    pub seven_day: Option<Window>,
    /// Every other limit.
    pub models: Vec<Window>,
    /// The name of the plan.
    pub plan: Option<String>,
    /// Where the numbers came from.
    pub source: Source,
    /// What went wrong on the last try; the numbers, if any, are from before.
    pub problem: Option<Problem>,
    /// Free resets still held.
    pub reset_credits: Vec<ResetCredit>,
}

/// One account and what it has used.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Account {
    /// The agent it belongs to, such as `claudeCode`, `codex`, `antigravity`, `glm`, `kimi` or
    /// `cursor`. More may be added.
    pub id: String,
    /// What it has used.
    pub usage: Usage,
}

/// Every account the user keeps on the island, in the order shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Report {
    /// Accounts with numbers or a problem to tell. One whose values this version does not know
    /// is left out.
    #[serde(deserialize_with = "known")]
    pub accounts: Vec<Account>,
}

fn known<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Account>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Read {
        Known(Box<Account>),
        Unknown(IgnoredAny),
    }
    let all = Vec::<Read>::deserialize(from)?;
    Ok(all
        .into_iter()
        .filter_map(|one| match one {
            Read::Known(account) => Some(*account),
            Read::Unknown(_) => None,
        })
        .collect())
}

/// What to ask for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ask {
    /// Also look again now. The answer holds what is known; newer numbers arrive as `report`.
    pub refresh: bool,
}

service! {
    /// How much of each AI plan is used.
    pub trait AgentUsage as AgentUsageV1 = "agent-usage/v1" {
        /// What is known now.
        async fn usage(Ask) -> Report;
        /// Every change of the numbers.
        state report -> Report;
    }
}
