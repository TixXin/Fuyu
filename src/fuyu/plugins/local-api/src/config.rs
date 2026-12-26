use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_base::timer::Wait;
use fuyu_system_data::fs::{KnownDirs, Put, Read, Stat, State};
use serde::{Deserialize, Serialize};

use crate::services::{Fs, Timer};

pub const CONFIG_FILE_NAME: &str = "local-api.json";
pub const PREFERRED_PORT: u16 = 39_271;
pub const MAX_CONFIG_BYTES: u64 = 64 * 1024;
pub const READ_CHUNK_BYTES: u64 = 128 * 1024;
const TOKEN_BYTES: usize = 32;
const PACE_BUDGET_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Allowed {
    pub write: bool,
    pub notify: bool,
    pub activities: bool,
    pub clipboard_read: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalApiConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub allow_write: bool,
    #[serde(default)]
    pub allow_notify: bool,
    #[serde(default)]
    pub allow_activities: bool,
    #[serde(default = "preferred_port")]
    pub port: u16,
    #[serde(default)]
    pub token: String,
}

fn preferred_port() -> u16 {
    PREFERRED_PORT
}

impl Default for LocalApiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            allow_write: false,
            allow_notify: false,
            allow_activities: false,
            port: PREFERRED_PORT,
            token: String::new(),
        }
    }
}

impl LocalApiConfig {
    pub fn apply(&mut self, allowed: Allowed) {
        self.allow_write = allowed.write;
        self.allow_notify = allowed.notify;
        self.allow_activities = allowed.activities;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigPaths {
    pub primary: String,
    pub mirror: Option<String>,
}

impl ConfigPaths {
    pub fn from_known(known: &KnownDirs) -> Self {
        let norm = |value: &str| value.replace('\\', "/").trim_end_matches('/').to_owned();
        let dev_lane = known
            .data
            .as_deref()
            .is_some_and(|data| data.contains("com.tixxin.fuyu-next.dev"));
        let fuyu_data = known.data.as_deref().and_then(|data| {
            let cleaned = norm(data);
            cleaned.strip_suffix("/engine/data/@fuyu/local-api").map(str::to_owned)
        });
        if dev_lane {
            let primary = match fuyu_data {
                Some(root) => format!("{root}/{CONFIG_FILE_NAME}"),
                None => CONFIG_FILE_NAME.to_owned(),
            };
            return Self { primary, mirror: None };
        }
        let primary = match (fuyu_data, known.home.as_deref()) {
            (Some(root), _) if !root.is_empty() => format!("{root}/{CONFIG_FILE_NAME}"),
            (_, Some(home)) if !home.trim().is_empty() => format!("{}/.fuyu/{CONFIG_FILE_NAME}", norm(home)),
            _ => CONFIG_FILE_NAME.to_owned(),
        };
        let mirror = known
            .config
            .as_deref()
            .filter(|cfg| !cfg.trim().is_empty())
            .map(|cfg| format!("{}/com.tixxin.fuyu/{CONFIG_FILE_NAME}", norm(cfg)))
            .filter(|mirror| *mirror != primary);
        Self { primary, mirror }
    }
}

pub fn generate_token() -> Result<String, String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not create an access token: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn is_valid_token(token: &str) -> bool {
    token.len() == TOKEN_BYTES * 2 && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn parse_config(text: &str) -> Option<LocalApiConfig> {
    if text.starts_with('\u{feff}') {
        return None;
    }
    serde_json::from_str::<LocalApiConfig>(text).ok()
}

pub fn normalize_loaded(raw: Option<&str>, fallback_port: u16, fallback_token: &str) -> Result<(LocalApiConfig, bool), String> {
    let mut changed = false;
    let mut config = match raw.and_then(parse_config) {
        Some(parsed) => parsed,
        None => {
            if raw.is_some() {
                changed = true;
            }
            LocalApiConfig {
                port: if fallback_port == 0 { PREFERRED_PORT } else { fallback_port },
                token: if raw.is_none() && is_valid_token(fallback_token) {
                    fallback_token.to_owned()
                } else {
                    String::new()
                },
                ..LocalApiConfig::default()
            }
        }
    };
    if config.port == 0 {
        config.port = PREFERRED_PORT;
        changed = true;
    }
    if !is_valid_token(&config.token) {
        config.token = generate_token()?;
        changed = true;
    }
    Ok((config, changed))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadText {
    Missing,
    TooLarge(u64),
    Content(String),
}

pub struct TurnPace {
    timer: Option<Arc<dyn Timer>>,
    spent: usize,
}

impl TurnPace {
    pub fn new(timer: Option<Arc<dyn Timer>>) -> Self {
        Self { timer, spent: 0 }
    }

    pub async fn spend(&mut self, bytes: usize) {
        self.spent = self.spent.saturating_add(bytes);
        if self.spent >= PACE_BUDGET_BYTES {
            self.spent = 0;
            if let Some(timer) = &self.timer {
                let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
            }
        }
    }
}

pub async fn read_text_bounded(
    fs: &dyn Fs,
    path: &str,
    max_bytes: u64,
    pace: &mut TurnPace,
) -> Result<ReadText, String> {
    let statuses = fs
        .stat(Caller::default(), Stat { paths: vec![path.to_owned()] })
        .await
        .map_err(|failure| failure.message)?;
    let Some(status) = statuses.first() else {
        return Ok(ReadText::Missing);
    };
    match status.state {
        State::Missing => return Ok(ReadText::Missing),
        State::Unreachable => return Err(format!("{path} is unreachable")),
        State::Present => {}
    }
    if status.link {
        return Err(format!("{path} is a link"));
    }
    if status.size > max_bytes {
        return Ok(ReadText::TooLarge(status.size));
    }
    let mut out = Vec::with_capacity(usize::try_from(status.size).unwrap_or(0));
    let mut offset = 0_u64;
    loop {
        if offset >= status.size && status.size > 0 {
            break;
        }
        let left = max_bytes.saturating_sub(offset);
        if left == 0 {
            return Ok(ReadText::TooLarge(offset.saturating_add(1)));
        }
        let wanted = left.min(READ_CHUNK_BYTES);
        let chunk = fs
            .read(
                Caller::default(),
                Read {
                    path: path.to_owned(),
                    offset,
                    length: Some(wanted),
                    blob: false,
                },
            )
            .await
            .map_err(|failure| failure.message)?;
        let bytes = match chunk.content {
            Content::Bytes(raw) => raw.0,
            Content::Text(text) => text.into_bytes(),
            Content::Blob(_) => return Ok(ReadText::TooLarge(chunk.size)),
        };
        if bytes.is_empty() {
            break;
        }
        let got = bytes.len();
        if (out.len().saturating_add(got)) as u64 > max_bytes {
            return Ok(ReadText::TooLarge((out.len().saturating_add(got)) as u64));
        }
        out.extend_from_slice(&bytes);
        offset = offset.saturating_add(got as u64);
        pace.spend(got).await;
        if (got as u64) < wanted {
            break;
        }
    }
    String::from_utf8(out)
        .map(ReadText::Content)
        .map_err(|_| format!("{path} is not valid UTF-8"))
}

pub async fn save_config(
    fs: &dyn Fs,
    paths: &ConfigPaths,
    config: &LocalApiConfig,
) -> Result<Option<String>, String> {
    let text = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    fs.write(
        Caller::default(),
        Put {
            path: paths.primary.clone(),
            content: Content::Text(text.clone()),
        },
    )
    .await
    .map_err(|failure| format!("Could not write {}: {}", paths.primary, failure.message))?;
    if let Some(mirror) = paths.mirror.as_ref().filter(|mirror| *mirror != &paths.primary) {
        let copied = fs
            .write(
                Caller::default(),
                Put {
                    path: mirror.clone(),
                    content: Content::Text(text),
                },
            )
            .await;
        if copied.is_err() {
            return Ok(Some(mirror.clone()));
        }
    }
    Ok(None)
}
