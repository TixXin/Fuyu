use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Id as BlobId, Read as BlobRead};
use fuyu_system_base::pieces::{Text, fields, items};
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_input::clipboard::{Data, Kind, Read as ClipRead};
use fuyu_system_legacy::Wanted;

use crate::capture::{host_of, remember_consent};
use crate::conversation::MAX_OPEN_TEXT;
use crate::grapheme::{char_count, cut_whole};
use crate::services::{AskBlob, AskClipboard, AskLegacy};

pub const CONSENT_KEY: &str = "fuyu-screenshot-ask-consent";
pub const TRANSLATION_SETTINGS_KEY: &str = "fuyu-translation-settings";
const CHUNK_BYTES: u64 = 32 * 1024;
const MAX_READ_BYTES: u64 = 256 * 1024;

#[derive(Debug)]
pub enum ClipboardFound {
    Text(String),
    Picture(u64),
    Empty,
    Skipped,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LegacyAsk {
    pub consented: Vec<String>,
    pub custom_host: String,
}

pub fn looks_like_secret(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
        return false;
    }
    let prefixes = [
        "sk-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "github_pat_",
        "AKIA",
        "AIza",
        "xoxb-",
        "xoxp-",
        "glpat-",
    ];
    if prefixes.iter().any(|prefix| trimmed.starts_with(prefix)) && trimmed.len() >= 20 {
        return true;
    }
    if trimmed.starts_with("eyJ") && trimmed.matches('.').count() == 2 && trimmed.len() >= 36 {
        return true;
    }
    if trimmed.len() >= 32 && trimmed.is_ascii() {
        let upper = trimmed.bytes().any(|byte| byte.is_ascii_uppercase());
        let lower = trimmed.bytes().any(|byte| byte.is_ascii_lowercase());
        let digit = trimmed.bytes().any(|byte| byte.is_ascii_digit());
        if upper && lower && digit {
            return true;
        }
    }
    false
}

pub(crate) async fn read_clipboard(
    clipboard: Arc<dyn AskClipboard>,
    blobs: Arc<dyn AskBlob>,
    timer: Arc<dyn Timer>,
    by_hand: bool,
) -> ClipboardFound {
    let kinds = if by_hand {
        vec![Kind::Text, Kind::Image]
    } else {
        vec![Kind::Text]
    };
    let Ok(current) = clipboard
        .read(
            Caller::default(),
            ClipRead {
                kinds,
                include_private: by_hand,
                seq: None,
            },
        )
        .await
    else {
        return ClipboardFound::Empty;
    };
    if current.private && !by_hand {
        if let Some(Data::Blob(id)) = current.image {
            let _ = blobs.release(Caller::default(), BlobId { id }).await;
        }
        if let Some(Data::Blob(id)) = current.text {
            let _ = blobs.release(Caller::default(), BlobId { id }).await;
        }
        return ClipboardFound::Skipped;
    }
    match current.text {
        Some(Data::Inline(raw)) => {
            if let Some(Data::Blob(id)) = current.image {
                let _ = blobs.release(Caller::default(), BlobId { id }).await;
            }
            if raw.trim().is_empty() {
                return ClipboardFound::Empty;
            }
            if !by_hand && looks_like_secret(&raw) {
                return ClipboardFound::Skipped;
            }
            ClipboardFound::Text(cut_whole(&raw, MAX_OPEN_TEXT).to_owned())
        }
        Some(Data::Blob(id)) => {
            if let Some(Data::Blob(img_id)) = current.image {
                let _ = blobs.release(Caller::default(), BlobId { id: img_id }).await;
            }
            let text = read_text_blob(&*blobs, timer, id).await;
            let _ = blobs.release(Caller::default(), BlobId { id }).await;
            match text {
                Some(found) if !found.trim().is_empty() => {
                    if !by_hand && looks_like_secret(&found) {
                        ClipboardFound::Skipped
                    } else {
                        ClipboardFound::Text(cut_whole(&found, MAX_OPEN_TEXT).to_owned())
                    }
                }
                _ => ClipboardFound::Empty,
            }
        }
        Some(Data::Path(_)) | None => match current.image {
            Some(Data::Blob(id)) if by_hand => ClipboardFound::Picture(id),
            Some(Data::Blob(id)) => {
                let _ = blobs.release(Caller::default(), BlobId { id }).await;
                ClipboardFound::Empty
            }
            _ => ClipboardFound::Empty,
        },
    }
}

async fn read_text_blob(blobs: &dyn AskBlob, timer: Arc<dyn Timer>, id: u64) -> Option<String> {
    let total = blobs.size(Caller::default(), BlobId { id }).await.ok()?;
    if total == 0 {
        return Some(String::new());
    }
    let cap = total.min(MAX_READ_BYTES);
    let expected = if total > MAX_READ_BYTES {
        cap + 4
    } else {
        total
    };
    let mut assembler = Text::default();
    let mut pace = Pace::new(timer);
    let mut offset = 0u64;
    while offset < cap {
        let length = CHUNK_BYTES.min(cap - offset);
        let bytes = blobs
            .read(
                Caller::default(),
                BlobRead {
                    id,
                    offset,
                    length: Some(length),
                },
            )
            .await
            .ok()?;
        if bytes.0.is_empty() {
            break;
        }
        offset += bytes.0.len() as u64;
        pace.spend(bytes.0.len()).await;
        assembler.add(&bytes.0, expected)?;
    }
    let assembled = assembler.done();
    if char_count(&assembled) > MAX_OPEN_TEXT {
        return Some(cut_whole(&assembled, MAX_OPEN_TEXT).to_owned());
    }
    Some(assembled)
}

pub(crate) async fn fetch_legacy(
    legacy: Arc<dyn AskLegacy>,
    timer: Arc<dyn Timer>,
) -> Result<Option<LegacyAsk>, Failure> {
    let wanted = Wanted {
        keys: vec![
            CONSENT_KEY.to_owned(),
            TRANSLATION_SETTINGS_KEY.to_owned(),
        ],
    };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    let has_any = settings.values.contains_key(CONSENT_KEY)
        || settings.values.contains_key(TRANSLATION_SETTINGS_KEY);
    if !has_any && !settings.complete {
        return Ok(None);
    }
    let mut out = LegacyAsk::default();
    let mut pace = Pace::new(timer);
    if let Some(raw) = settings.values.get(CONSENT_KEY)
        && let Some(entries) = items(raw.trim_start_matches('\u{feff}'), &mut pace).await
    {
        for entry in entries {
            pace.spend(entry.len()).await;
            if entry.len() <= 360
                && let Ok(parsed) = serde_json::from_str::<String>(entry)
            {
                remember_consent(&mut out.consented, &parsed);
            }
        }
    }
    if let Some(raw) = settings.values.get(TRANSLATION_SETTINGS_KEY)
        && let Some(entries) = fields(raw.trim_start_matches('\u{feff}'), &mut pace).await
    {
        for (name, value) in entries {
            pace.spend(name.len() + value.len()).await;
            if name == "customBaseUrl"
                && value.len() <= 1024
                && let Ok(url) = serde_json::from_str::<String>(value)
            {
                out.custom_host = host_of(&url);
            }
        }
    }
    Ok(Some(out))
}
