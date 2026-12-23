use std::{
    fs::{self, File},
    future::Future,
    io::{self, BufReader, Write},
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
    system::download_mirrors::{self, after_skipping, claim_body, send_from, Lane, Source},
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
    Stale,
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
    let _ = fs::remove_file(&part);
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
            Failure::Stale => {}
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
    loop {
        match fetch_once(events, client, source, lane, part, pack, progress).await {
            Err(Failure::Stale) => {}
            done => return done,
        }
    }
}

async fn fetch_once(events: &dyn EventSink, client: &reqwest::Client, source: &Source, lane: &Lane, part: &Path, pack: &Pack, progress: &Progress) -> Result<(), Failure> {
    let mut have = fs::metadata(part).map_or(0, |found| found.len());
    let (response, start) = unless_cancelled(send_from(client.get(&source.url), have)).await?.map_err(other)?;
    let mut response = response.error_for_status().map_err(other)?;
    lane.moved();
    let head = unless_cancelled(claim_body(&mut response, lane)).await?.map_err(other)?;
    if head.whole && start == 0 {
        matches_pack(&Sha256::digest(head.chunks.concat()), pack)?;
    }
    if head.whole {
        unless_cancelled(lane.claim()).await?;
        have = start;
    }
    let limit = pack.bytes.saturating_mul(2);
    let mut hasher = Sha256::new();
    let mut file = if have > 0 {
        io::copy(&mut File::open(part).map_err(other)?, &mut hasher).map_err(other)?;
        fs::OpenOptions::new().append(true).open(part).map_err(other)?
    } else {
        File::create(part).map_err(other)?
    };
    let mut downloaded: u64 = have;
    let mut skip = have - start;
    let mut reported = Instant::now();
    let mut keep = |chunk: &[u8]| -> Result<(), Failure> {
        let chunk = after_skipping(&mut skip, chunk);
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > limit {
            let _ = fs::remove_file(part);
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
        lane.received(chunk.len());
        keep(&chunk)?;
    }
    file.flush().map_err(other)?;
    drop(file);
    matches_pack(&hasher.finalize(), pack).map_err(|failure| {
        let _ = fs::remove_file(part);
        if have > 0 {
            Failure::Stale
        } else {
            failure
        }
    })
}
