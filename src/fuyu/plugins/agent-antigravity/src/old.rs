use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Kind, Read, Stat, State};
use serde_json::Value;

use crate::hooks::gemini_dir;
use crate::model::{Mode, normalize_prefixes_value};
use crate::services::{Fs, Legacy};

const OLD_DIRS: [&str; 2] = [
    "plugins-v3/data/@fuyu/antigravity-approval",
    "plugins/data/@fuyu/antigravity-approval",
];
const MAX_CONFIG_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportOutcome {
    RetryLater,
    Done {
        adopted: BTreeMap<String, Value>,
        settings_lost: bool,
    },
}

pub fn parse_old_config(text: &str) -> Option<BTreeMap<String, Value>> {
    let clean = text.trim_start_matches('\u{feff}');
    let val: Value = serde_json::from_str(clean).ok()?;
    let obj = val.as_object()?;

    let mode = if let Some(raw_mode) = obj.get("mode") {
        let mode_str = raw_mode.as_str()?;
        Mode::parse(mode_str)?
    } else {
        let enabled = obj.get("enabled")?.as_bool()?;
        if enabled { Mode::Strict } else { Mode::Turbo }
    };

    let mut out = BTreeMap::new();
    out.insert("mode".to_owned(), Value::String(mode.as_str().to_owned()));

    for key in ["skipReadOnly", "followCliRules", "allowCloudAi"] {
        if let Some(v) = obj.get(key) {
            let b = v.as_bool()?;
            out.insert(key.to_owned(), Value::Bool(b));
        }
    }

    if let Some(prefixes_val) = obj.get("allowPrefixes") {
        let (prefixes, _) = normalize_prefixes_value(prefixes_val)?;
        out.insert("allowPrefixes".to_owned(), Value::String(prefixes.join("\n")));
    }

    Some(out)
}

async fn read_bytes(fs: &dyn Fs, path: &str) -> Result<Option<Vec<u8>>, ()> {
    let stats = fs
        .stat(Caller::default(), Stat { paths: vec![path.to_owned()] })
        .await
        .map_err(|_| ())?;
    match stats.first().map(|s| (s.state, s.kind)) {
        Some((State::Missing, _)) => return Ok(None),
        Some((State::Present, Some(Kind::File))) => {}
        Some((State::Present, _)) => return Ok(None),
        _ => return Err(()),
    }
    let contents = fs
        .read(
            Caller::default(),
            Read {
                path: path.to_owned(),
                offset: 0,
                length: Some(MAX_CONFIG_BYTES),
                blob: false,
            },
        )
        .await
        .map_err(|_| ())?;
    let bytes = match contents.content {
        Content::Bytes(b) => b.0,
        Content::Text(t) => t.into_bytes(),
        Content::Blob(_) => return Ok(Some(Vec::new())),
    };
    Ok(Some(bytes))
}

fn parse_bytes(bytes: Vec<u8>) -> Result<BTreeMap<String, Value>, ()> {
    let text = String::from_utf8(bytes).map_err(|_| ())?;
    parse_old_config(&text).ok_or(())
}

async fn has_quarantined_bad(fs: &dyn Fs, dir: &str) -> Result<bool, ()> {
    let stats = fs
        .stat(Caller::default(), Stat { paths: vec![dir.to_owned()] })
        .await
        .map_err(|_| ())?;
    match stats.first().map(|s| (s.state, s.kind)) {
        Some((State::Missing, _)) => return Ok(false),
        Some((State::Present, Some(Kind::Dir))) => {}
        _ => return Ok(false),
    }
    let listing = fs
        .list(Caller::default(), At { path: dir.to_owned() })
        .await
        .map_err(|_| ())?;
    Ok(listing
        .entries
        .iter()
        .any(|entry| entry.name.starts_with("config.json.bad-")))
}

async fn read_old_plugin_folder(
    fs: &dyn Fs,
    dir: &str,
) -> Result<Option<Result<BTreeMap<String, Value>, ()>>, ()> {
    let main_path = format!("{dir}/config.json");
    let bak_path = format!("{dir}/config.json.bak");

    if let Some(main_bytes) = read_bytes(fs, &main_path).await? {
        match parse_bytes(main_bytes) {
            Ok(parsed) => return Ok(Some(Ok(parsed))),
            Err(()) => {
                if let Some(bak_bytes) = read_bytes(fs, &bak_path).await?
                    && let Ok(parsed) = parse_bytes(bak_bytes)
                {
                    return Ok(Some(Ok(parsed)));
                }
                return Ok(Some(Err(())));
            }
        }
    }

    if let Some(bak_bytes) = read_bytes(fs, &bak_path).await? {
        return Ok(Some(parse_bytes(bak_bytes)));
    }

    if has_quarantined_bad(fs, dir).await? {
        return Ok(Some(Err(())));
    }

    Ok(None)
}

async fn has_old_reply_marker(fs: &dyn Fs, gemini: &str) -> bool {
    if gemini.is_empty() {
        return false;
    }
    for rel in ["config/plugins/fuyu/rules/AGENTS.md", "GEMINI.md"] {
        let path = format!("{gemini}/{rel}");
        if let Ok(Some(bytes)) = read_bytes(fs, &path).await
            && let Ok(text) = String::from_utf8(bytes)
            && text.contains("<!-- fuyu: reply marker")
        {
            return true;
        }
    }
    false
}

pub async fn import(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    configured_gemini: String,
) -> ImportOutcome {
    let Ok(home_info) = legacy.home(Caller::default(), ()).await else {
        return ImportOutcome::RetryLater;
    };
    let Some(raw_old_home) = home_info.path else {
        return ImportOutcome::Done {
            adopted: BTreeMap::new(),
            settings_lost: false,
        };
    };
    let old_home = raw_old_home.replace('\\', "/").trim_end_matches('/').to_owned();
    if old_home.is_empty() {
        return ImportOutcome::Done {
            adopted: BTreeMap::new(),
            settings_lost: false,
        };
    }

    let Ok(dirs) = fs.known_dirs(Caller::default(), ()).await else {
        return ImportOutcome::RetryLater;
    };
    let user_home = dirs.home.unwrap_or_default();

    let mut candidates = BTreeMap::new();
    let mut settings_lost = false;
    let mut effective_configured = configured_gemini;

    let overrides_path = format!("{old_home}/agent-config-dirs.json");
    match read_bytes(&*fs, &overrides_path).await {
        Ok(Some(bytes)) => {
            if let Ok(text) = String::from_utf8(bytes)
                && let Ok(val) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
                && let Some(dir) = val["overrides"]["antigravity"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                candidates.insert("configDir".to_owned(), Value::String(dir.to_owned()));
                if effective_configured.trim().is_empty() {
                    effective_configured = dir.to_owned();
                }
            }
        }
        Ok(None) => {}
        Err(()) => return ImportOutcome::RetryLater,
    }

    for sub in OLD_DIRS {
        let dir = format!("{old_home}/{sub}");
        match read_old_plugin_folder(&*fs, &dir).await {
            Ok(Some(Ok(map))) => {
                candidates.extend(map);
                break;
            }
            Ok(Some(Err(()))) => {
                settings_lost = true;
                break;
            }
            Ok(None) => {}
            Err(()) => return ImportOutcome::RetryLater,
        }
    }

    let target_gemini = gemini_dir(&effective_configured, &user_home);
    if has_old_reply_marker(&*fs, &target_gemini).await {
        candidates.insert("replyMarker".to_owned(), Value::Bool(true));
    }

    let mut adopted = BTreeMap::new();
    if !candidates.is_empty() {
        let Ok(written) = legacy.adopt_settings(Caller::default(), candidates.clone()).await else {
            return ImportOutcome::RetryLater;
        };
        for key in written {
            if let Some(val) = candidates.remove(&key) {
                adopted.insert(key, val);
            }
        }
    }

    ImportOutcome::Done {
        adopted,
        settings_lost,
    }
}
