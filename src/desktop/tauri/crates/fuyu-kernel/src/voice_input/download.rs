use std::{
    fs::{self, File},
    future::Future,
    io::{BufReader, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use fuyu_base::user_error::UserError;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{
    events::{EventSink, Target},
    system::download_mirrors::{self, claim_body, Lane, Source},
};

use super::model;
use super::packs::{Pack, RUNTIME};

pub const PROGRESS_EVENT: &str = "voice-input-model-progress";
const TOTAL_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
const CANCEL_POLL: Duration = Duration::from_millis(100);

static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceModelProgress {
    pub stage: &'static str,
    pub downloaded: u64,
    pub total: u64,
    pub source: &'static str,
}

#[derive(Debug)]
pub(super) enum Failure {
    Cancelled,
    Other(String),
}

fn emit_progress(events: &dyn EventSink, progress: VoiceModelProgress) {
    if let Ok(payload) = serde_json::to_value(progress) {
        events.send(Target::Everywhere, PROGRESS_EVENT, payload);
    }
}

pub fn is_downloading() -> bool {
    DOWNLOADING.load(Ordering::SeqCst)
}

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

#[cfg(test)]
pub(super) fn reset_cancel() {
    CANCEL.store(false, Ordering::SeqCst);
}

pub async fn download(root: PathBuf, user_agent: &str, events: Arc<dyn EventSink>) -> Result<(), UserError> {
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return Err(UserError::new("voiceInput.downloadBusy", "The speech model is already downloading."));
    }
    CANCEL.store(false, Ordering::SeqCst);
    let result = run(&root, user_agent, events.as_ref()).await;
    DOWNLOADING.store(false, Ordering::SeqCst);
    emit_progress(events.as_ref(), VoiceModelProgress { stage: "done", downloaded: 0, total: 0, source: "" });
    result
}

pub(super) struct Progress {
    pub(super) done: u64,
    pub(super) total: u64,
}

fn failed(error: impl std::fmt::Display) -> UserError {
    UserError::new("voiceInput.downloadFailed", "Could not download the speech model.").detail(error)
}

async fn run(root: &Path, user_agent: &str, events: &dyn EventSink) -> Result<(), UserError> {
    if RUNTIME.is_none() {
        return Err(failed("Voice input is not available on this system."));
    }
    fs::create_dir_all(root).map_err(failed)?;
    let client = download_mirrors::client(user_agent, TOTAL_TIMEOUT).map_err(failed)?;
    let missing = model::missing(root);
    let mut progress = Progress { done: 0, total: missing.iter().map(|pack| pack.bytes).sum() };
    for pack in missing {
        let source = get(events, &client, root, pack, &progress).await?;
        install(events, root, pack, source, &progress).await?;
        progress.done = progress.done.saturating_add(pack.bytes);
    }
    Ok(())
}

async fn get(events: &dyn EventSink, client: &reqwest::Client, root: &Path, pack: &'static Pack, progress: &Progress) -> Result<&'static str, UserError> {
    let part = model::archive_path(root, pack);
    let sources = download_mirrors::sources(pack.url);
    let cancelled = |failure: &Failure| matches!(failure, Failure::Cancelled);
    let attempts = download_mirrors::race(sources, download_mirrors::hedging(), cancelled, |source, lane| {
        let part = &part;
        async move { fetch(events, client, &source, &lane, part, pack, progress).await }
    })
    .await;
    let failures = match attempts {
        Ok(((), source)) => return Ok(source),
        Err(failures) => failures,
    };
    let _ = fs::remove_file(&part);
    let mut messages = Vec::new();
    for (source, failure) in failures {
        match failure {
            Failure::Cancelled => return Err(UserError::new("voiceInput.downloadCancelled", "The download was cancelled.")),
            Failure::Other(message) => messages.push(format!("{source}: {message}")),
        }
    }
    Err(failed(messages.join("; ")))
}

async fn install(events: &dyn EventSink, root: &Path, pack: &'static Pack, source: &'static str, progress: &Progress) -> Result<(), UserError> {
    let done = progress.done.saturating_add(pack.bytes);
    emit_progress(events, VoiceModelProgress { stage: "unpack", downloaded: done, total: progress.total, source });
    let part = model::archive_path(root, pack);
    let target = model::pack_dir(root, pack);
    let unpacked = tokio::task::spawn_blocking(move || {
        let result = File::open(&part).map_err(|error| error.to_string()).and_then(|file| model::unpack(pack, BufReader::new(file), &target));
        let _ = fs::remove_file(&part);
        result
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    unpacked.map_err(|error| UserError::new("voiceInput.unpackFailed", "Could not unpack the speech model.").detail(error))
}

fn other(error: impl std::fmt::Display) -> Failure {
    Failure::Other(error.to_string())
}

async fn unless_cancelled<T>(work: impl Future<Output = T>) -> Result<T, Failure> {
    let mut work = std::pin::pin!(work);
    loop {
        if CANCEL.load(Ordering::SeqCst) {
            return Err(Failure::Cancelled);
        }
        if let Ok(done) = tokio::time::timeout(CANCEL_POLL, work.as_mut()).await {
            return Ok(done);
        }
    }
}

fn matches_pack(digest: &[u8], pack: &Pack) -> Result<(), Failure> {
    let digest = model::sha256_hex(digest);
    if digest == pack.sha256 {
        Ok(())
    } else {
        Err(Failure::Other(format!("Checksum mismatch: {digest}")))
    }
}

pub(super) async fn fetch(events: &dyn EventSink, client: &reqwest::Client, source: &Source, lane: &Lane, part: &Path, pack: &Pack, progress: &Progress) -> Result<(), Failure> {
    let mut response = unless_cancelled(client.get(&source.url).send()).await?.map_err(other)?.error_for_status().map_err(other)?;
    lane.moved();
    let head = unless_cancelled(claim_body(&mut response, lane)).await?.map_err(other)?;
    if head.whole {
        matches_pack(&Sha256::digest(head.chunks.concat()), pack)?;
        unless_cancelled(lane.claim()).await?;
    }
    let limit = pack.bytes.saturating_mul(2);
    let mut file = File::create(part).map_err(other)?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut reported = Instant::now();
    let mut keep = |chunk: &[u8]| -> Result<(), Failure> {
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > limit {
            return Err(Failure::Other("The file is larger than expected.".to_string()));
        }
        hasher.update(chunk);
        file.write_all(chunk).map_err(other)?;
        if reported.elapsed() >= PROGRESS_EVERY {
            reported = Instant::now();
            let done = progress.done.saturating_add(downloaded.min(pack.bytes));
            emit_progress(events, VoiceModelProgress { stage: "download", downloaded: done, total: progress.total, source: source.name });
        }
        Ok(())
    };
    for chunk in &head.chunks {
        keep(chunk)?;
    }
    while let Some(chunk) = unless_cancelled(response.chunk()).await?.map_err(other)? {
        keep(&chunk)?;
    }
    file.flush().map_err(other)?;
    matches_pack(&hasher.finalize(), pack)
}
