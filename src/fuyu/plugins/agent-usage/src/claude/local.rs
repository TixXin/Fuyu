use fuyu_contracts_ai::usage::{Source, Usage};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::api;
use crate::{
    host::{Facts, Host, join},
    parse,
};

const HUD_LIMIT: u64 = 64 * 1024;
const CONFIG_LIMIT: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    stamp: Option<(String, u64, i64)>,
    pub account: Option<String>,
    pub organization: Option<String>,
    pub usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Config {
    #[serde(rename = "cachedUsageUtilization", default)]
    cached: Value,
    #[serde(rename = "oauthAccount", default)]
    account: Value,
}

fn profile(text: &str) -> Option<Profile> {
    let config: Config = serde_json::from_str(text).ok()?;
    let account = parse::text(&config.account["accountUuid"]);
    let organization = parse::text(&config.account["organizationUuid"]);
    let cached = &config.cached;
    let fetched = cached["fetchedAtMs"].as_i64().filter(|at| *at > 0);
    let foreign = account
        .as_deref()
        .zip(cached["accountUuid"].as_str())
        .is_some_and(|(mine, theirs)| mine != theirs);
    let usage = fetched.filter(|_| !foreign).and_then(|fetched| {
        let limits = api::limits(&cached["utilization"])?;
        Some(Usage {
            updated_ms: Some(fetched),
            five_hour: limits.five_hour,
            seven_day: limits.seven_day,
            reset_credits: limits.reset_credits,
            source: Source::Api,
            ..Usage::default()
        })
    });
    Some(Profile {
        stamp: None,
        account,
        organization,
        usage,
    })
}

pub async fn read_profile(host: &Host, path: &str, known: Profile) -> Profile {
    let Some(status) = host.stat(path).await else {
        return Profile::default();
    };
    let stamp = status
        .modified_ms
        .map(|modified| (path.to_owned(), status.size, modified));
    if stamp.is_some() && known.stamp == stamp {
        return known;
    }
    let text = host.text(path, CONFIG_LIMIT).await;
    let read = text.as_deref().and_then(profile).unwrap_or_default();
    Profile { stamp, ..read }
}

pub fn snapshot(text: &str) -> Option<Usage> {
    let snapshot: Value = serde_json::from_str(text).ok()?;
    let window = |value: &Value, name: &str, used: &str| {
        let used = value[used].as_f64().filter(|used| used.is_finite())?;
        Some(parse::window(
            name,
            used.clamp(0.0, 100.0),
            value["resets_at"].as_str().and_then(parse::iso_ms),
        ))
    };
    let scoped = snapshot["model_scoped"].as_array().into_iter().flatten();
    let usage = Usage {
        updated_ms: snapshot["updated_at"].as_str().and_then(parse::iso_ms),
        five_hour: window(&snapshot["five_hour"], "", "used_percentage"),
        seven_day: window(&snapshot["seven_day"], "", "used_percentage"),
        models: scoped
            .filter_map(|model| window(model, &parse::text(&model["display_name"])?, "utilization"))
            .collect(),
        plan: parse::text(&snapshot["balance_label"]),
        source: Source::Hud,
        ..Usage::default()
    };
    parse::has_windows(&usage).then_some(usage)
}

pub async fn hud(host: &Host, facts: &Facts, dir: &str) -> Option<Usage> {
    let config = host
        .text(&join(dir, "plugins/claude-hud/config.json"), HUD_LIMIT)
        .await?;
    let config: Value = serde_json::from_str(&config).ok()?;
    let path = ["externalUsagePath", "externalUsageWritePath"]
        .iter()
        .filter_map(|key| config["display"][*key].as_str())
        .find_map(|path| facts.expand(path))?;
    snapshot(&host.text(&path, HUD_LIMIT).await?)
}
