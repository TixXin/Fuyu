use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::Value;

use super::sessions::parse_timestamp_ms;

const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024;
pub const USAGE_FRESH_MS: i64 = 30 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    pub name: String,
    pub used: f64,
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetCredit {
    pub id: String,
    pub remaining: u32,
    pub total: u32,
    pub expires_at: Option<i64>,
    pub redeem_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsage<E = ()> {
    pub updated_at: Option<i64>,
    pub five_hour: Option<UsageWindow>,
    pub seven_day: Option<UsageWindow>,
    pub models: Vec<UsageWindow>,
    pub plan: Option<String>,
    pub source: UsageSource,
    pub error: Option<E>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reset_credits: Vec<ResetCredit>,
}

impl AgentUsage<()> {
    pub fn into_typed<E>(self) -> AgentUsage<E> {
        AgentUsage {
            updated_at: self.updated_at,
            five_hour: self.five_hour,
            seven_day: self.seven_day,
            models: self.models,
            plan: self.plan,
            source: self.source,
            error: None,
            reset_credits: self.reset_credits,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageSource {
    Hud,
    Statusline,
    Api,
    Magpie,
    Codex,
    Glm,
    Kimi,
    Antigravity,
    AntigravityCloud,
    Cursor,
    ClaudeDesktop,
}

pub fn snapshot_path(claude_dir: &Path, home_dir: &Path) -> Option<PathBuf> {
    let config = fs::read_to_string(claude_dir.join("plugins").join("claude-hud").join("config.json")).ok()?;
    let config = serde_json::from_str::<Value>(&config).ok()?;
    let display = &config["display"];
    ["externalUsagePath", "externalUsageWritePath"]
        .iter()
        .filter_map(|key| display[*key].as_str())
        .find_map(|path| expand_path(path, home_dir))
}

pub fn expand_path(path: &str, home_dir: &Path) -> Option<PathBuf> {
    let path = path.trim();
    let mut expanded = String::with_capacity(path.len());
    let mut rest = match path.strip_prefix('~') {
        Some(after) if after.is_empty() || after.starts_with(['/', '\\']) => {
            expanded.push_str(&home_dir.to_string_lossy());
            after
        }
        _ => path,
    };
    while let Some(start) = rest.find("${") {
        let end = rest[start..].find('}')? + start;
        expanded.push_str(&rest[..start]);
        expanded.push_str(&env::var(&rest[start + 2..end]).ok()?);
        rest = &rest[end + 1..];
    }
    expanded.push_str(rest);
    let path = PathBuf::from(expanded);
    path.is_absolute().then_some(path)
}

pub fn parse_snapshot(text: &str) -> Option<AgentUsage> {
    let snapshot = serde_json::from_str::<Value>(text).ok()?;
    let window = |value: &Value, name: &str, used_key: &str| {
        let used = value[used_key].as_f64().filter(|used| used.is_finite())?;
        Some(UsageWindow {
            name: name.to_string(),
            used: used.clamp(0.0, 100.0),
            resets_at: value["resets_at"].as_str().and_then(parse_timestamp_ms),
        })
    };
    let models = snapshot["model_scoped"]
        .as_array()
        .map(|models| {
            models
                .iter()
                .filter_map(|model| {
                    let name = model["display_name"].as_str().map(str::trim).filter(|name| !name.is_empty())?;
                    window(model, name, "utilization")
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let usage = AgentUsage {
        updated_at: snapshot["updated_at"].as_str().and_then(parse_timestamp_ms),
        five_hour: window(&snapshot["five_hour"], "", "used_percentage"),
        seven_day: window(&snapshot["seven_day"], "", "used_percentage"),
        models,
        plan: snapshot["balance_label"].as_str().map(str::trim).filter(|plan| !plan.is_empty()).map(str::to_string),
        source: UsageSource::Hud,
        error: None,
        reset_credits: Vec::new(),
    };
    (usage.five_hour.is_some() || usage.seven_day.is_some() || !usage.models.is_empty()).then_some(usage)
}

pub fn claude_dir(home_dir: &Path) -> PathBuf {
    super::claude_code::config_dir(home_dir)
}

pub fn read_usage(home_dir: &Path) -> Option<AgentUsage> {
    let path = snapshot_path(&claude_dir(home_dir), home_dir)?;
    let mut text = String::new();
    fs::File::open(path).ok()?.take(MAX_SNAPSHOT_BYTES).read_to_string(&mut text).ok()?;
    parse_snapshot(&text)
}

pub fn newest<E>(first: Option<AgentUsage<E>>, second: Option<AgentUsage<E>>) -> Option<AgentUsage<E>> {
    match (first, second) {
        (Some(first), Some(second)) => Some(if second.updated_at > first.updated_at { second } else { first }),
        (first, second) => first.or(second),
    }
}

pub fn needs_fallback<E>(local: Option<&AgentUsage<E>>, now_ms: i64) -> bool {
    let Some(local) = local else { return true };
    let recent = local.updated_at.is_some_and(|at| now_ms - at < USAGE_FRESH_MS);
    let live = [&local.five_hour, &local.seven_day]
        .into_iter()
        .flatten()
        .chain(local.models.iter())
        .any(|window| window.resets_at.is_none_or(|reset| reset > now_ms));
    !(recent && live)
}
