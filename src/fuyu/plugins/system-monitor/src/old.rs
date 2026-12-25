use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::{Text, fields};
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{Contents, Read};
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::model::round1;
use crate::services::{Fs, Legacy};

pub const CONFIG_DIR: &str = "plugins-v3/data/@fuyu/system-monitor";
pub const PIECE_BYTES: u64 = 128 * 1024;
pub const MAX_OLD_BYTES: u64 = 4 * 1024 * 1024;
pub const BIG_IMPORT_BYTES: u64 = 512 * 1024;
const MAX_SCALAR_RAW: usize = 4_096;
const MAX_NESTED_RAW: usize = 64 * 1024;

const BOOLEAN_KEYS: [&str; 10] = [
    "showOnBar",
    "barCpu",
    "barMemory",
    "barCpuTemperature",
    "barGpuTemperature",
    "barVram",
    "barNetwork",
    "barDisk",
    "barBattery",
    "backgroundHistory",
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OldImported {
    pub fixed_zone_c: Option<f64>,
    pub big: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OldOutcome {
    Done(OldImported),
    NotReady,
    Damaged,
    TooLarge,
}

enum ReadPiece {
    Missing,
    Damaged,
    TooLarge,
    Text { body: String, bytes: u64 },
}

async fn read_chunked(fs: &dyn Fs, path: String, pace: &mut Pace) -> Result<ReadPiece, Failure> {
    let mut text = Text::default();
    loop {
        let request = Read {
            path: path.clone(),
            offset: text.read(),
            length: Some(PIECE_BYTES),
            blob: false,
        };
        match fs.read(Caller::default(), request).await {
            Ok(Contents { content, size }) => {
                if size > MAX_OLD_BYTES {
                    return Ok(ReadPiece::TooLarge);
                }
                let more = match content {
                    Content::Bytes(Bytes(bytes)) => bytes,
                    Content::Text(s) => s.into_bytes(),
                    Content::Blob(_) => return Ok(ReadPiece::Damaged),
                };
                let chunk_len = more.len();
                let Some(done) = text.add(&more, size) else {
                    return Ok(ReadPiece::Damaged);
                };
                pace.spend(chunk_len).await;
                if done {
                    return Ok(ReadPiece::Text {
                        body: text.done(),
                        bytes: size,
                    });
                }
            }
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => {
                return Ok(ReadPiece::Missing);
            }
            Err(failure) => return Err(failure),
        }
    }
}

fn parse_setting_value(key: &str, raw: &str) -> Option<Value> {
    if raw.len() > MAX_SCALAR_RAW {
        return None;
    }
    let parsed: Value = serde_json::from_str(raw).ok()?;
    match key {
        "intervalMs" => {
            let number = match &parsed {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse::<serde_json::Number>().ok().and_then(|n| n.as_f64()),
                _ => None,
            }?;
            if !number.is_finite() {
                return None;
            }
            let clamped = (number.round() as i64).clamp(1_000, 10_000);
            let snapped = match clamped {
                ..=1_500 => 1_000,
                1_501..=3_500 => 2_000,
                3_501..=7_500 => 5_000,
                _ => 10_000,
            };
            Some(Value::from(snapped))
        }
        "layout" => {
            let layout = parsed.as_str()?;
            matches!(layout, "auto" | "single" | "double").then(|| Value::String(layout.to_owned()))
        }
        other if BOOLEAN_KEYS.contains(&other) => parsed.as_bool().map(Value::Bool),
        _ => None,
    }
}

fn collect_from_pairs(pairs: &[(String, &str)], out: &mut BTreeMap<String, Value>) {
    for (key, raw) in pairs {
        if let Some(val) = parse_setting_value(key, raw) {
            out.insert(key.clone(), val);
        }
    }
}

async fn parse_config(text: &str, pace: &mut Pace) -> Option<BTreeMap<String, Value>> {
    let trimmed = text.trim_start_matches('\u{feff}');
    let top = fields(trimmed, pace).await?;
    let mut out = BTreeMap::new();
    for (key, raw) in &top {
        if key == "settings"
            && raw.len() <= MAX_NESTED_RAW
            && let Some(nested) = fields(raw, pace).await
        {
            collect_from_pairs(&nested, &mut out);
        }
    }
    collect_from_pairs(&top, &mut out);
    Some(out)
}

async fn parse_thermal_zone(text: &str, pace: &mut Pace) -> Option<Option<f64>> {
    let trimmed = text.trim_start_matches('\u{feff}');
    let top = fields(trimmed, pace).await?;
    for (key, raw) in top.into_iter().rev() {
        if matches!(key.as_str(), "fixedC" | "fixedZoneC" | "remembered")
            && raw.len() <= MAX_SCALAR_RAW
        {
            let value: Value = serde_json::from_str(raw).ok()?;
            if value.is_null() {
                return Some(None);
            }
            if let Some(num) = value.as_f64().filter(|v| v.is_finite() && *v > 0.0 && *v < 150.0) {
                return Some(Some(round1(num)));
            }
        }
    }
    Some(None)
}

pub async fn import_old(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
) -> Result<OldOutcome, Failure> {
    let settings = legacy.settings(Caller::default(), Wanted::default()).await?;
    if !settings.complete {
        return Ok(OldOutcome::NotReady);
    }
    let Some(raw_home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(OldOutcome::Done(OldImported::default()));
    };
    let home = raw_home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return Ok(OldOutcome::Done(OldImported::default()));
    }

    let mut pace = Pace::new(timer);
    let mut total_read: u64 = 0;
    let mut saw_damaged = false;
    let mut saw_too_large = false;
    let mut adopted: Option<BTreeMap<String, Value>> = None;

    for suffix in ["config.json", "config.json.bak"] {
        let path = format!("{home}/{CONFIG_DIR}/{suffix}");
        match read_chunked(&*fs, path, &mut pace).await? {
            ReadPiece::Missing => {}
            ReadPiece::TooLarge => saw_too_large = true,
            ReadPiece::Damaged => saw_damaged = true,
            ReadPiece::Text { body, bytes } => {
                total_read = total_read.saturating_add(bytes);
                match parse_config(&body, &mut pace).await {
                    Some(values) => {
                        adopted = Some(values);
                        saw_damaged = false;
                        saw_too_large = false;
                        break;
                    }
                    None => saw_damaged = true,
                }
            }
        }
    }

    if adopted.is_none() {
        if saw_too_large {
            return Ok(OldOutcome::TooLarge);
        }
        if saw_damaged {
            return Ok(OldOutcome::Damaged);
        }
    }

    if let Some(values) = adopted
        && !values.is_empty()
    {
        legacy.adopt_settings(Caller::default(), values).await?;
    }

    let mut fixed_zone_c = None;
    for suffix in ["thermal-zone.json", "thermal-zone.json.bak"] {
        let path = format!("{home}/{CONFIG_DIR}/{suffix}");
        match read_chunked(&*fs, path, &mut pace).await? {
            ReadPiece::Missing => {}
            ReadPiece::TooLarge => return Ok(OldOutcome::TooLarge),
            ReadPiece::Damaged => {}
            ReadPiece::Text { body, bytes } => {
                total_read = total_read.saturating_add(bytes);
                if let Some(parsed) = parse_thermal_zone(&body, &mut pace).await {
                    fixed_zone_c = parsed;
                    break;
                }
            }
        }
    }

    pace.rest().await;
    Ok(OldOutcome::Done(OldImported {
        fixed_zone_c,
        big: total_read >= BIG_IMPORT_BYTES,
    }))
}
