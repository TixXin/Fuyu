use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{TURN_BYTES, Wait};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{Put, Read, Rename};
use serde_json::{Map, Value};

use crate::model::{
    BarStyle, COUNTDOWN_OPTIONS, FONT_MAX, FONT_MIN, LineHeightMode, MAX_SCRIPTS, SPEED_MAX, SPEED_MIN,
    StoredScripts, TextAlignMode, VISIBLE_LINES_OPTIONS, clamp_f64, normalize_script, sample_scripts,
};
use crate::services::{Fs, Legacy, Timer};

pub const SCRIPTS_FILE: &str = "scripts.json";
pub const SCRIPTS_BAK: &str = "scripts.json.bak";
pub const SCRIPTS_TMP: &str = "scripts.json.tmp";

const LEGACY_SCRIPTS: &str = "plugins-v3/data/@fuyu/teleprompter/scripts.json";
const LEGACY_CONFIG: &str = "plugins-v3/data/@fuyu/teleprompter/config.json";

const CHUNK_BYTES: usize = 512 * 1024;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug)]
pub enum StartupOutcome {
    Existing(StoredScripts),
    RecoveredBackup(StoredScripts),
    CorruptEmpty,
    Unreadable(Failure),
    Imported { stored: StoredScripts, mark_imported: bool },
    LegacyUnreadable,
    FreshSample { stored: StoredScripts, mark_imported: bool },
}

async fn yield_turn(timer: &dyn Timer) {
    let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
}

pub async fn read_chunked(fs: &dyn Fs, timer: &dyn Timer, path: &str) -> Result<Option<String>, Failure> {
    let mut offset = 0u64;
    let mut buf = Vec::new();
    loop {
        let req = Read { path: path.to_owned(), offset, length: Some(CHUNK_BYTES as u64), blob: false };
        let contents = match fs.read(Caller::default(), req).await {
            Ok(c) => c,
            Err(failure) if failure.code == Failure::NOT_FOUND => return Ok(None),
            Err(failure) => return Err(failure),
        };
        if contents.size > MAX_FILE_BYTES {
            return Err(Failure::new(Failure::TOO_LARGE, format!("{path} exceeds {} bytes", MAX_FILE_BYTES)));
        }
        let chunk = match contents.content {
            Content::Bytes(bytes) => bytes.0,
            Content::Text(text) => text.into_bytes(),
            Content::Blob(_) => return Err(Failure::new(Failure::BAD_PARAMS, "unexpected blob response")),
        };
        let len = chunk.len();
        buf.extend_from_slice(&chunk);
        offset = offset.saturating_add(len as u64);
        if len == 0 || offset >= contents.size {
            break;
        }
        yield_turn(timer).await;
    }
    String::from_utf8(buf).map(Some).map_err(|_| Failure::new(Failure::BAD_PARAMS, format!("{path} is not UTF-8")))
}

pub async fn write_atomic(fs: &dyn Fs, timer: &dyn Timer, path: &str, bak: &str, tmp: &str, payload: &str) -> Result<(), Failure> {
    let bytes = payload.as_bytes();
    let mut offset = 0usize;
    let mut first = true;
    loop {
        let end = (offset + CHUNK_BYTES).min(bytes.len());
        let piece = Bytes(bytes[offset..end].to_vec());
        let put = Put { path: tmp.to_owned(), content: Content::Bytes(piece) };
        if first {
            fs.write(Caller::default(), put).await?;
            first = false;
        } else {
            fs.append(Caller::default(), put).await?;
        }
        offset = end;
        if offset >= bytes.len() {
            break;
        }
        yield_turn(timer).await;
    }
    let backup = Rename { from: path.to_owned(), to: bak.to_owned(), replace: true };
    match fs.rename(Caller::default(), backup).await {
        Ok(()) => {}
        Err(failure) if failure.code == Failure::NOT_FOUND => {}
        Err(failure) => return Err(failure),
    }
    let swap = Rename { from: tmp.to_owned(), to: path.to_owned(), replace: true };
    fs.rename(Caller::default(), swap).await
}

pub async fn save_scripts(fs: Arc<dyn Fs>, timer: Arc<dyn Timer>, stored: StoredScripts) -> Result<(), Failure> {
    let payload = serde_json::to_string(&stored)
        .map_err(|err| Failure::new(Failure::BAD_PARAMS, format!("encode scripts failed: {err}")))?;
    write_atomic(&*fs, &*timer, SCRIPTS_FILE, SCRIPTS_BAK, SCRIPTS_TMP, &payload).await
}

async fn parse_scripts_paced(raw: &str, now_ms: u64, timer: &dyn Timer) -> Option<StoredScripts> {
    let value: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let obj = value.as_object()?;
    let list = obj.get("scripts")?.as_array()?;
    let mut seen = Vec::new();
    let mut scripts = Vec::new();
    let mut spent = 0usize;
    for (index, item) in list.iter().enumerate() {
        if scripts.len() >= MAX_SCRIPTS {
            break;
        }
        if let Some(entry) = normalize_script(item, index, now_ms) {
            spent += entry.title.len() + entry.body.len() + 64;
            if !seen.iter().any(|known| known == &entry.id) {
                seen.push(entry.id.clone());
                scripts.push(entry);
            }
        }
        if spent >= TURN_BYTES {
            spent = 0;
            yield_turn(timer).await;
        }
    }
    let active_raw = obj.get("activeId").and_then(Value::as_str);
    let active_id = active_raw
        .filter(|id| scripts.iter().any(|item| item.id == *id))
        .map(str::to_owned)
        .or_else(|| scripts.first().map(|item| item.id.clone()));
    let sample = obj.get("sample").and_then(Value::as_bool) == Some(true);
    Some(StoredScripts { scripts, active_id, sample })
}

pub fn extract_legacy_settings(obj: &Map<String, Value>) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    if let Some(speed) = obj.get("speed").and_then(Value::as_f64).filter(|n| n.is_finite()) {
        let clamped = clamp_f64(speed, f64::from(SPEED_MIN), f64::from(SPEED_MAX)).round() as i64;
        out.insert("speed".to_owned(), Value::from(clamped));
    }
    if let Some(font) = obj.get("fontSize").and_then(Value::as_f64).filter(|n| n.is_finite()) {
        let clamped = clamp_f64(font, f64::from(FONT_MIN), f64::from(FONT_MAX)).round() as i64;
        out.insert("fontSize".to_owned(), Value::from(clamped));
    }
    if let Some(lh) = obj.get("lineHeight").and_then(Value::as_str).and_then(LineHeightMode::parse) {
        out.insert("lineHeight".to_owned(), Value::from(lh.as_str()));
    }
    if let Some(lines) = obj
        .get("visibleLines")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| VISIBLE_LINES_OPTIONS.contains(n))
    {
        out.insert("visibleLines".to_owned(), Value::from(i64::from(lines)));
    }
    if let Some(align) = obj.get("align").and_then(Value::as_str).and_then(TextAlignMode::parse) {
        out.insert("align".to_owned(), Value::from(align.as_str()));
    }
    if let Some(cd) = obj
        .get("countdownSec")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| COUNTDOWN_OPTIONS.contains(n))
    {
        out.insert("countdownSec".to_owned(), Value::from(i64::from(cd)));
    }
    if let Some(style) = obj.get("barStyle").and_then(Value::as_str).and_then(BarStyle::parse) {
        out.insert("barStyle".to_owned(), Value::from(style.as_str()));
    }
    for key in ["pauseOnHover", "loop", "showGuide", "showProgress", "showInBar"] {
        if let Some(flag) = obj.get(key).and_then(Value::as_bool) {
            out.insert(key.to_owned(), Value::from(flag));
        }
    }
    out
}

async fn read_legacy_config(fs: &dyn Fs, legacy: &dyn Legacy, timer: &dyn Timer, home: &str) -> bool {
    let mut damaged = false;
    for path in [format!("{home}/{LEGACY_CONFIG}"), format!("{home}/{LEGACY_CONFIG}.bak")] {
        let raw = match read_chunked(fs, timer, &path).await {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(_) => {
                damaged = true;
                continue;
            }
        };
        let parsed: Option<Map<String, Value>> = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}'))
            .ok()
            .and_then(|v| v.as_object().cloned());
        if let Some(obj) = parsed {
            let adopted = extract_legacy_settings(&obj);
            if !adopted.is_empty() {
                let _ = legacy.adopt_settings(Caller::default(), adopted).await;
            }
            return true;
        }
        damaged = true;
    }
    !damaged
}

enum LegacyScriptsRead {
    Found(StoredScripts),
    Missing,
    Unreadable,
}

async fn read_legacy_scripts(fs: &dyn Fs, timer: &dyn Timer, home: &str, now_ms: u64) -> LegacyScriptsRead {
    let mut problem = false;
    for path in [format!("{home}/{LEGACY_SCRIPTS}"), format!("{home}/{LEGACY_SCRIPTS}.bak")] {
        let raw = match read_chunked(fs, timer, &path).await {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(_) => {
                problem = true;
                continue;
            }
        };
        if let Some(stored) = parse_scripts_paced(&raw, now_ms, timer).await {
            return LegacyScriptsRead::Found(stored);
        }
        problem = true;
    }
    if problem { LegacyScriptsRead::Unreadable } else { LegacyScriptsRead::Missing }
}

pub async fn load_startup(
    fs: Arc<dyn Fs>,
    legacy: Arc<dyn Legacy>,
    timer: Arc<dyn Timer>,
    now_ms: u64,
    zh: bool,
    already_imported: bool,
) -> StartupOutcome {
    match read_chunked(&*fs, &*timer, SCRIPTS_FILE).await {
        Ok(Some(raw)) => {
            if let Some(stored) = parse_scripts_paced(&raw, now_ms, &*timer).await {
                return StartupOutcome::Existing(stored);
            }
            let bad = Rename {
                from: SCRIPTS_FILE.to_owned(),
                to: format!("{SCRIPTS_FILE}.bad-{now_ms}"),
                replace: true,
            };
            let _ = fs.rename(Caller::default(), bad).await;
            return recover_from_backup(&*fs, &*timer, now_ms).await;
        }
        Err(failure) => return StartupOutcome::Unreadable(failure),
        Ok(None) => {}
    }

    match read_chunked(&*fs, &*timer, SCRIPTS_BAK).await {
        Ok(Some(raw)) => {
            if let Some(stored) = parse_scripts_paced(&raw, now_ms, &*timer).await {
                let _ = save_scripts(Arc::clone(&fs), Arc::clone(&timer), stored.clone()).await;
                return StartupOutcome::RecoveredBackup(stored);
            }
            return StartupOutcome::CorruptEmpty;
        }
        Err(failure) => return StartupOutcome::Unreadable(failure),
        Ok(None) => {}
    }

    let mut mark_imported = already_imported;
    if !already_imported
        && let Ok(home) = legacy.home(Caller::default(), ()).await
    {
        if let Some(dir) = home.path {
            let clean = dir.replace('\\', "/");
            let clean = clean.trim_end_matches('/');
            let cfg_ok = read_legacy_config(&*fs, &*legacy, &*timer, clean).await;
            match read_legacy_scripts(&*fs, &*timer, clean, now_ms).await {
                LegacyScriptsRead::Found(stored) => {
                    let _ = save_scripts(Arc::clone(&fs), Arc::clone(&timer), stored.clone()).await;
                    return StartupOutcome::Imported { stored, mark_imported: cfg_ok };
                }
                LegacyScriptsRead::Unreadable => {
                    return StartupOutcome::LegacyUnreadable;
                }
                LegacyScriptsRead::Missing => {
                    mark_imported = cfg_ok;
                }
            }
        } else {
            mark_imported = true;
        }
    }

    let samples = sample_scripts(zh, now_ms);
    let active_id = samples.first().map(|item| item.id.clone());
    let stored = StoredScripts { scripts: samples, active_id, sample: true };
    StartupOutcome::FreshSample { stored, mark_imported }
}

async fn recover_from_backup(fs: &dyn Fs, timer: &dyn Timer, now_ms: u64) -> StartupOutcome {
    match read_chunked(fs, timer, SCRIPTS_BAK).await {
        Ok(Some(raw)) => {
            if let Some(stored) = parse_scripts_paced(&raw, now_ms, timer).await {
                if let Ok(payload) = serde_json::to_string(&stored) {
                    let _ = write_atomic(fs, timer, SCRIPTS_FILE, SCRIPTS_BAK, SCRIPTS_TMP, &payload).await;
                }
                StartupOutcome::RecoveredBackup(stored)
            } else {
                StartupOutcome::CorruptEmpty
            }
        }
        Err(failure) => StartupOutcome::Unreadable(failure),
        Ok(None) => StartupOutcome::CorruptEmpty,
    }
}
