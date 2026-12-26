use std::{
    env, fs,
    io::BufReader,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use serde_json::Value;

use super::{source, ClaudeUsage};

const MAX_CONFIG_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Default)]
struct Config {
    usage: Option<ClaudeUsage>,
    account: Option<String>,
    organization: Option<String>,
}

type Cache = Option<(PathBuf, SystemTime, Config)>;

static CACHE: Mutex<Cache> = Mutex::new(None);

pub fn read(home_dir: &Path) -> Option<ClaudeUsage> {
    read_config(home_dir)?.usage
}

pub(super) fn signed_in_account(home_dir: &Path) -> Option<String> {
    read_config(home_dir)?.account
}

pub fn signed_in_organization(home_dir: &Path) -> Option<String> {
    read_config(home_dir)?.organization
}

fn read_config(home_dir: &Path) -> Option<Config> {
    let path = config_path(home_dir);
    let meta = fs::metadata(&path).ok()?;
    if meta.len() > MAX_CONFIG_BYTES {
        return None;
    }
    let modified = meta.modified().ok()?;
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((cached_path, cached_at, config)) = cache.as_ref() {
        if *cached_path == path && *cached_at == modified {
            return Some(config.clone());
        }
    }
    let file = fs::File::open(&path).ok()?;
    let config = serde_json::from_reader::<_, Value>(BufReader::new(file))
        .map(|config| Config {
            usage: parse(&config),
            account: config["oauthAccount"]["accountUuid"].as_str().map(str::to_string),
            organization: config["oauthAccount"]["organizationUuid"].as_str().map(str::to_string),
        })
        .unwrap_or_default();
    *cache = Some((path, modified, config.clone()));
    Some(config)
}

fn config_path(home_dir: &Path) -> PathBuf {
    crate::agent_status::config_dirs::override_for("claudeCode")
        .or_else(|| {
            env::var_os("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute())
        })
        .map_or_else(|| home_dir.join(".claude.json"), |dir| dir.join(".claude.json"))
}

pub(super) fn parse(config: &Value) -> Option<ClaudeUsage> {
    let cached = &config["cachedUsageUtilization"];
    let fetched_at = cached["fetchedAtMs"].as_f64().filter(|at| at.is_finite() && *at > 0.0)? as u64;
    if let (Some(signed_in), Some(owner)) = (config["oauthAccount"]["accountUuid"].as_str(), cached["accountUuid"].as_str()) {
        if signed_in != owner {
            return None;
        }
    }
    let limits = source::parse_api_usage(&cached["utilization"].to_string()).ok()?;
    Some(ClaudeUsage {
        five_hour: limits.five_hour,
        seven_day: limits.seven_day,
        updated_at: Some(fetched_at),
        error: None,
        reset_credits: limits.reset_credits,
    })
}
