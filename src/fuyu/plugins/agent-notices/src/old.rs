use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{Fs, Read};
use fuyu_system_legacy::{Legacy, Wanted};
use serde_json::{Value, json};

use crate::detect::{MAX_SEEN, remember_seen};
use crate::packs::{PACKS_DIR, SoundPack, is_valid_pack_id, list_packs_in};
use crate::sounds::{BUILTIN_PACK, SoundEvent};

pub const OLD_SETTINGS_KEY: &str = "fuyu-settings";
pub const OLD_SOUNDS_KEY: &str = "fuyu-agent-sounds";
pub const OLD_SEEN_KEY: &str = "fuyu-agent-seen-turns";
const ATTENTION_FILE: &str = "agent-attention.json";

#[derive(Clone, Debug, Default)]
pub struct Migrated {
    pub complete: bool,
    pub adopted: BTreeMap<String, Value>,
    pub pack: Option<String>,
    pub seen: Vec<(String, u64)>,
    pub legacy_home: Option<String>,
    pub legacy_packs: Vec<SoundPack>,
}

fn str_one_of<'a>(obj: &'a serde_json::Map<String, Value>, key: &str, allowed: &[&'a str], fallback: &'a str) -> &'a str {
    obj.get(key)
        .and_then(Value::as_str)
        .and_then(|v| allowed.iter().copied().find(|item| *item == v))
        .unwrap_or(fallback)
}

fn int_one_of(obj: &serde_json::Map<String, Value>, key: &str, allowed: &[i64], fallback: i64) -> i64 {
    let parsed = obj.get(key).and_then(|val| {
        val.as_i64().or_else(|| {
            val.as_f64()
                .filter(|n| n.is_finite() && n.fract() == 0.0)
                .map(|n| n as i64)
        })
    });
    parsed
        .filter(|v| allowed.contains(v))
        .unwrap_or(fallback)
}

fn bool_or(obj: &serde_json::Map<String, Value>, key: &str, fallback: bool) -> bool {
    obj.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

fn valid_clock(raw: &str) -> bool {
    crate::sounds::parse_clock(raw).is_some()
}

pub fn map_old_settings(
    fuyu_settings: Option<&str>,
    fuyu_sounds: Option<&str>,
) -> (BTreeMap<String, Value>, Option<String>) {
    let mut out = BTreeMap::new();
    let mut chosen_pack = None;
    let settings_obj = fuyu_settings
        .and_then(|raw| serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')).ok())
        .and_then(|val| match val {
            Value::Object(map) => Some(map),
            _ => None,
        });
    let ran_before = settings_obj.is_some();

    if let Some(obj) = &settings_obj {
        let legacy_waiting = obj.get("agentAlertWaiting").and_then(Value::as_bool).unwrap_or(true);
        let approval = bool_or(obj, "agentAlertApproval", legacy_waiting);
        let question = bool_or(obj, "agentAlertQuestion", legacy_waiting);
        out.insert("agentAlertApproval".into(), Value::Bool(approval));
        out.insert("agentAlertQuestion".into(), Value::Bool(question));
        out.insert("agentAlertCompleted".into(), Value::Bool(bool_or(obj, "agentAlertCompleted", true)));
        out.insert("agentAlertFailed".into(), Value::Bool(bool_or(obj, "agentAlertFailed", true)));
        out.insert(
            "agentAlertStarted".into(),
            Value::String(str_one_of(obj, "agentAlertStarted", &["everyTurn", "newSession", "off", "hidden"], "everyTurn").to_owned()),
        );
        out.insert(
            "agentAlertSeconds".into(),
            Value::from(int_one_of(obj, "agentAlertSeconds", &[0, 3, 5, 8, 15, 30], 5)),
        );
        out.insert(
            "agentRemindSeconds".into(),
            Value::from(int_one_of(obj, "agentRemindSeconds", &[0, 30, 60, 120, 300], 60)),
        );
        out.insert(
            "agentNoticeYourTurnSeconds".into(),
            Value::from(int_one_of(obj, "agentNoticeYourTurnSeconds", &[0, 10, 15, 30], 10)),
        );
        out.insert(
            "agentNoticeFailedSeconds".into(),
            Value::from(int_one_of(obj, "agentNoticeFailedSeconds", &[0, 10, 30], 0)),
        );
        out.insert(
            "agentNoticeHoverHold".into(),
            Value::Bool(bool_or(obj, "agentNoticeHoverHold", true)),
        );
        out.insert(
            "agentNoticeAfterHoverSeconds".into(),
            Value::from(int_one_of(obj, "agentNoticeAfterHoverSeconds", &[1, 2, 3, 5, 8], 3)),
        );
        out.insert(
            "agentNoticeHoverMaxSeconds".into(),
            Value::from(int_one_of(obj, "agentNoticeHoverMaxSeconds", &[30, 60, 120, 0], 120)),
        );
        out.insert(
            "agentNoticeStyle".into(),
            Value::String(str_one_of(obj, "agentNoticeStyle", &["status", "compact", "wings"], "status").to_owned()),
        );
        out.insert(
            "agentNoticeStack".into(),
            Value::String(str_one_of(obj, "agentNoticeStack", &["peek", "count", "wings"], "peek").to_owned()),
        );
        out.insert(
            "agentNoticeMessageLines".into(),
            Value::from(int_one_of(obj, "agentNoticeMessageLines", &[4, 6, 8, 12, 0], 6)),
        );
        out.insert(
            "agentNoticeCommandLines".into(),
            Value::from(int_one_of(obj, "agentNoticeCommandLines", &[1, 2, 3, 5], 3)),
        );
        out.insert(
            "agentNoticeMarkdown".into(),
            Value::Bool(bool_or(obj, "agentNoticeMarkdown", true)),
        );
        out.insert(
            "agentNoticeMeta".into(),
            Value::String(str_one_of(obj, "agentNoticeMeta", &["hover", "inline"], "hover").to_owned()),
        );
        out.insert(
            "agentNoticeClick".into(),
            Value::String(str_one_of(obj, "agentNoticeClick", &["window", "page"], "window").to_owned()),
        );
        out.insert(
            "agentNoticeRecentBar".into(),
            Value::Bool(bool_or(obj, "agentNoticeRecentBar", true)),
        );
        out.insert(
            "agentNoticeRecentLimit".into(),
            Value::from(int_one_of(obj, "agentNoticeRecentLimit", &[3, 5, 10], 5)),
        );
    }

    let sounds_obj = fuyu_sounds
        .and_then(|raw| serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')).ok())
        .and_then(|val| match val {
            Value::Object(map) => Some(map),
            _ => None,
        });

    if let Some(raw) = &sounds_obj {
        out.insert("soundEnabled".into(), Value::Bool(bool_or(raw, "enabled", true)));
        let volume = raw
            .get("volume")
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .map(|n| n.round().clamp(0.0, 100.0) as i64)
            .unwrap_or(70);
        out.insert("soundVolume".into(), Value::from(volume));
        out.insert(
            "soundQuietWhenInFront".into(),
            Value::Bool(bool_or(raw, "quietWhenInFront", true)),
        );
        let events_obj = raw.get("events").and_then(Value::as_object);
        let mut enabled_events = Vec::new();
        for event in SoundEvent::ALL {
            let fallback = !matches!(event, SoundEvent::Start | SoundEvent::Ack | SoundEvent::Idle);
            let on = events_obj
                .and_then(|map| map.get(event.name()))
                .and_then(Value::as_bool)
                .unwrap_or(fallback);
            if on {
                enabled_events.push(Value::String(event.name().to_owned()));
            }
        }
        out.insert("soundEvents".into(), Value::Array(enabled_events));
        if let Some(qh) = raw.get("quietHours").and_then(Value::as_object) {
            out.insert("soundQuietHours".into(), Value::Bool(bool_or(qh, "enabled", false)));
            if let Some(start) = qh.get("start").and_then(Value::as_str).filter(|s| valid_clock(s)) {
                out.insert("soundQuietStart".into(), Value::String(start.to_owned()));
            }
            if let Some(end) = qh.get("end").and_then(Value::as_str).filter(|s| valid_clock(s)) {
                out.insert("soundQuietEnd".into(), Value::String(end.to_owned()));
            }
        }
        if let Some(pack) = raw.get("pack").and_then(Value::as_str)
            && (pack == BUILTIN_PACK || is_valid_pack_id(pack))
        {
            chosen_pack = Some(pack.to_owned());
        }
    } else if ran_before {
        let earlier: Vec<Value> = SoundEvent::ALL
            .into_iter()
            .filter(|event| !matches!(event, SoundEvent::Start | SoundEvent::Ack | SoundEvent::Idle))
            .map(|event| Value::String(event.name().to_owned()))
            .collect();
        out.insert("soundEvents".into(), Value::Array(earlier));
        out.insert("soundQuietWhenInFront".into(), json!(true));
    }

    (out, chosen_pack)
}

pub fn parse_old_seen(attention_json: Option<&str>, seen_turns_json: Option<&str>) -> Vec<(String, u64)> {
    let mut seen = Vec::new();
    if let Some(raw) = seen_turns_json
        && let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}'))
    {
        for (key, turn) in map {
            if let Some(at) = turn.as_u64().or_else(|| turn.as_i64().filter(|v| *v >= 0).map(|v| v as u64))
                && key.contains(':')
            {
                remember_seen(&mut seen, key, at);
            }
        }
    }
    if let Some(raw) = attention_json
        && let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}'))
        && let Some(items) = obj.get("seen").and_then(Value::as_array)
    {
        for pair in items.iter().take(MAX_SEEN) {
            if let Some(arr) = pair.as_array()
                && arr.len() == 2
                && let (Some(key), Some(at)) = (
                    arr[0].as_str(),
                    arr[1].as_u64().or_else(|| arr[1].as_i64().filter(|v| *v >= 0).map(|v| v as u64)),
                )
                && key.contains(':')
            {
                remember_seen(&mut seen, key.to_owned(), at);
            }
        }
    }
    seen
}

async fn read_text(fs: &dyn Fs, path: String) -> Result<Option<String>, Failure> {
    let request = Read {
        path,
        offset: 0,
        length: Some(512 * 1024),
        blob: false,
    };
    match fs.read(Caller::default(), request).await {
        Ok(found) => Ok(match found.content {
            Content::Text(text) => Some(text),
            Content::Bytes(bytes) => String::from_utf8(bytes.0).ok(),
            Content::Blob(_) => None,
        }),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(None),
        Err(failure) => Err(failure),
    }
}

pub async fn migrate(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    hidden_legacy: BTreeSet<String>,
) -> Result<Migrated, Failure> {
    let wanted = Wanted {
        keys: vec![
            OLD_SETTINGS_KEY.to_owned(),
            OLD_SOUNDS_KEY.to_owned(),
            OLD_SEEN_KEY.to_owned(),
        ],
    };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    let (adopted, pack) = map_old_settings(
        settings.values.get(OLD_SETTINGS_KEY).map(String::as_str),
        settings.values.get(OLD_SOUNDS_KEY).map(String::as_str),
    );
    if !adopted.is_empty() {
        let _ = legacy.adopt_settings(Caller::default(), adopted.clone()).await?;
    }
    let home = legacy.home(Caller::default(), ()).await?.path;
    let mut attention_text = None;
    let mut legacy_packs = Vec::new();
    let clean_home = home.map(|p| p.replace('\\', "/").trim_end_matches('/').to_owned());
    if let Some(dir) = &clean_home {
        attention_text = read_text(&*fs, format!("{dir}/{ATTENTION_FILE}")).await?;
        let packs_root = format!("{dir}/{PACKS_DIR}");
        for pack in list_packs_in(&*fs, &packs_root, true).await {
            if !hidden_legacy.contains(&pack.id) {
                legacy_packs.push(pack);
            }
        }
    }
    let seen = parse_old_seen(
        attention_text.as_deref(),
        settings.values.get(OLD_SEEN_KEY).map(String::as_str),
    );
    Ok(Migrated {
        complete: settings.complete,
        adopted,
        pack,
        seen,
        legacy_home: clean_home,
        legacy_packs,
    })
}
