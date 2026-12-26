use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::ask::caller_key;
use crate::config::{
    CONFIG_FILE_NAME, MAX_CONFIG_BYTES, PREFERRED_PORT, ReadText, TurnPace, is_valid_token,
    parse_config, read_text_bounded,
};
use crate::notify::is_valid_source;
use crate::services::{Fs, Legacy, Timer};

const KEY_NOTICE_MUTES: &str = "fuyu-plugin-notice-mutes";
const KEY_ASK_CALLERS: &str = "fuyu-agent-ask-callers";
const KEY_CLIPBOARD_SETTINGS: &str = "fuyu-clipboard-settings";
const KEY_LOCAL_API_TOOLS_ON: &str = "fuyu-local-api-tools-on";
const KEY_LOCAL_API_TOOLS_OFF: &str = "fuyu-local-api-tools-off";

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ImportedLegacy {
    pub complete: bool,
    pub preferred_port: Option<u16>,
    pub legacy_token: Option<String>,
    pub muted_sources: BTreeSet<String>,
    pub allowed_callers: BTreeSet<String>,
    pub tools_on: BTreeSet<String>,
    pub tools_off: BTreeSet<String>,
}

fn parse_string_set(raw: &str) -> BTreeSet<String> {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return BTreeSet::new();
    };
    let Some(items) = value.as_array() else {
        return BTreeSet::new();
    };
    items
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

fn parse_mutes(raw: &str) -> BTreeSet<String> {
    parse_string_set(raw)
        .into_iter()
        .map(|entry| {
            entry
                .strip_prefix("local-api/")
                .unwrap_or(&entry)
                .to_owned()
        })
        .filter(|source| is_valid_source(source))
        .collect()
}

fn parse_callers(raw: &str) -> BTreeSet<String> {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return BTreeSet::new();
    };
    let Some(items) = value.as_array() else {
        return BTreeSet::new();
    };
    let mut out = BTreeSet::new();
    for item in items {
        match item {
            Value::String(label) if !label.trim().is_empty() => {
                out.insert(label.trim().to_owned());
            }
            Value::Object(map) => {
                if let Some(source) = map
                    .get("source")
                    .or_else(|| map.get("client"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|src| !src.is_empty())
                {
                    let cwd = map.get("cwd").and_then(Value::as_str);
                    out.insert(caller_key(source, cwd));
                }
            }
            _ => {}
        }
    }
    out
}

pub async fn import_once(
    legacy: &dyn Legacy,
    fs: &dyn Fs,
    timer: Option<Arc<dyn Timer>>,
) -> ImportedLegacy {
    let home = legacy
        .home(Caller::default(), ())
        .await
        .ok()
        .and_then(|res| res.path);
    let settings = match legacy
        .settings(
            Caller::default(),
            Wanted {
                keys: vec![
                    KEY_NOTICE_MUTES.into(),
                    KEY_ASK_CALLERS.into(),
                    KEY_CLIPBOARD_SETTINGS.into(),
                    KEY_LOCAL_API_TOOLS_ON.into(),
                    KEY_LOCAL_API_TOOLS_OFF.into(),
                ],
            },
        )
        .await
    {
        Ok(res) => res,
        Err(_) => return ImportedLegacy::default(),
    };

    let mut out = ImportedLegacy {
        complete: settings.complete,
        ..ImportedLegacy::default()
    };
    let mut adopt: BTreeMap<String, Value> = BTreeMap::new();

    if let Some(old_dir) = home.as_deref().filter(|dir| !dir.trim().is_empty()) {
        let old_cfg_path = format!("{}/{CONFIG_FILE_NAME}", old_dir.replace('\\', "/").trim_end_matches('/'));
        let mut pace = TurnPace::new(timer);
        if let Ok(ReadText::Content(raw)) =
            read_text_bounded(fs, &old_cfg_path, MAX_CONFIG_BYTES, &mut pace).await
            && let Some(parsed) = parse_config(&raw)
        {
            if parsed.port != 0 && parsed.port != PREFERRED_PORT {
                out.preferred_port = Some(parsed.port);
            }
            if is_valid_token(&parsed.token) {
                out.legacy_token = Some(parsed.token);
            }
            adopt.insert("allowWrite".into(), Value::Bool(parsed.allow_write));
            adopt.insert("allowNotify".into(), Value::Bool(parsed.allow_notify));
            adopt.insert("allowActivities".into(), Value::Bool(parsed.allow_activities));
        }
    }

    if let Some(raw_clip) = settings.values.get(KEY_CLIPBOARD_SETTINGS)
        && let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw_clip)
        && let Some(Value::Bool(read_ok)) = map.get("localApiRead")
    {
        adopt.insert("allowClipboardRead".into(), Value::Bool(*read_ok));
    }

    if let Some(raw_mutes) = settings.values.get(KEY_NOTICE_MUTES) {
        out.muted_sources = parse_mutes(raw_mutes);
    }
    if let Some(raw_callers) = settings.values.get(KEY_ASK_CALLERS) {
        out.allowed_callers = parse_callers(raw_callers);
    }
    if let Some(raw_on) = settings.values.get(KEY_LOCAL_API_TOOLS_ON) {
        out.tools_on = parse_string_set(raw_on);
    }
    if let Some(raw_off) = settings.values.get(KEY_LOCAL_API_TOOLS_OFF) {
        out.tools_off = parse_string_set(raw_off);
    }

    if !adopt.is_empty() {
        let _ = legacy.adopt_settings(Caller::default(), adopt).await;
    }

    out
}
