use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_data::fs::{At, Fs, Kind, Read, Stat, State};

use crate::model::{Bookmark, Browser, is_profile_dir, profile_roots, score_bookmark, sort_ranked, tokens_of};
use crate::parse::parse_bookmarks_paced;

const CHUNK_BYTES: u64 = 128 * 1024;
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const SEARCH_BATCH: usize = 512;

#[derive(Debug, Clone, Default)]
pub struct Halt(Arc<AtomicBool>);

impl Halt {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn guard<F: Future>(&self, work: F) -> Guarded<F> {
        Guarded { halt: self.clone(), work: Some(Box::pin(work)) }
    }
}

pub struct Guarded<F> {
    halt: Halt,
    work: Option<Pin<Box<F>>>,
}

impl<F: Future> Future for Guarded<F> {
    type Output = Option<F::Output>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        if self.halt.0.load(Ordering::Relaxed) {
            self.work = None;
        }
        let Some(work) = self.work.as_mut() else {
            return Poll::Ready(None);
        };
        let done = work.as_mut().poll(context).map(Some);
        if done.is_ready() {
            self.work = None;
        }
        done
    }
}

#[derive(Debug, Clone)]
pub struct CachedFile {
    pub mtime_ms: i64,
    pub size: u64,
    pub bookmarks: Vec<Bookmark>,
}

pub type FileCache = BTreeMap<String, CachedFile>;

#[derive(Debug, Default)]
pub struct Loaded {
    pub files_found: usize,
    pub files_failed: usize,
    pub bookmarks: Vec<Bookmark>,
    pub cache: FileCache,
    pub bytes_read: usize,
}

struct Discovered {
    browser: Browser,
    profile: String,
    path: String,
    mtime_ms: Option<i64>,
    size: u64,
}

async fn read_chunked(fs: &dyn Fs, path: &str, pace: &mut Pace) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    let mut offset = 0_u64;
    loop {
        let req = Read::new(path.to_owned()).with_offset(offset).with_length(Some(CHUNK_BYTES)).with_blob(false);
        let contents = fs.read(Caller::default(), req).await.ok()?;
        let chunk = match contents.content {
            Content::Bytes(bytes) => bytes.0,
            Content::Text(text) => text.into_bytes(),
            Content::Blob(_) => return None,
        };
        if chunk.is_empty() {
            break;
        }
        let chunk_len = chunk.len();
        buf.extend_from_slice(&chunk);
        offset = offset.saturating_add(chunk_len as u64);
        pace.spend(chunk_len).await;
        if offset >= contents.size || (chunk_len as u64) < CHUNK_BYTES {
            break;
        }
        if offset >= MAX_FILE_BYTES {
            return None;
        }
    }
    Some(buf)
}

pub async fn load_bookmarks(fs: Arc<dyn Fs>, timer: Arc<dyn Timer>, system: String, mut cache: FileCache) -> Loaded {
    let mut pace = Pace::new(timer);
    let Ok(known) = fs.known_dirs(Caller::default(), ()).await else {
        cache.clear();
        return Loaded { cache, ..Loaded::default() };
    };
    let roots = profile_roots(&system, known.home.as_deref(), known.local_data.as_deref());
    let mut discovered = Vec::new();
    let mut active_paths = BTreeSet::new();
    let mut files_found = 0_usize;
    let mut files_failed = 0_usize;

    for (browser, root_path) in roots {
        let Ok(listing) = fs.list(Caller::default(), At::new(root_path.clone())).await else {
            continue;
        };
        let mut profiles: Vec<String> = listing
            .entries
            .into_iter()
            .filter(|entry| matches!(entry.kind, Kind::Dir | Kind::Link) && is_profile_dir(&entry.name))
            .map(|entry| entry.name)
            .collect();
        profiles.sort();
        if profiles.is_empty() {
            continue;
        }
        let paths: Vec<String> = profiles.iter().map(|profile| format!("{root_path}/{profile}/Bookmarks")).collect();
        let Ok(statuses) = fs.stat(Caller::default(), Stat::new(paths.clone())).await else {
            continue;
        };
        for ((profile, path), status) in profiles.into_iter().zip(paths).zip(statuses) {
            match status.state {
                State::Present if status.kind == Some(Kind::File) => {
                    files_found += 1;
                    active_paths.insert(path.clone());
                    discovered.push(Discovered { browser, profile, path, mtime_ms: status.modified_ms, size: status.size });
                }
                State::Unreachable => {
                    files_found += 1;
                    files_failed += 1;
                    cache.remove(&path);
                }
                _ => {}
            }
        }
    }

    cache.retain(|path, _| active_paths.contains(path));

    let mut all = Vec::new();
    let mut bytes_read = 0_usize;

    for file in discovered {
        if let Some(mtime_ms) = file.mtime_ms
            && let Some(cached) = cache.get(&file.path)
            && cached.mtime_ms == mtime_ms
            && cached.size == file.size
        {
            all.extend(cached.bookmarks.iter().cloned());
            pace.spend(cached.bookmarks.len().saturating_mul(64)).await;
            continue;
        }
        let Some(bytes) = read_chunked(fs.as_ref(), &file.path, &mut pace).await else {
            cache.remove(&file.path);
            files_failed += 1;
            continue;
        };
        bytes_read = bytes_read.saturating_add(bytes.len());
        let parsed = parse_bookmarks_paced(&bytes, file.browser, &file.profile, &mut pace).await;
        if let Some(mtime_ms) = file.mtime_ms {
            cache.insert(file.path, CachedFile { mtime_ms, size: file.size, bookmarks: parsed.clone() });
        }
        all.extend(parsed);
    }

    Loaded { files_found, files_failed, bookmarks: all, cache, bytes_read }
}

pub async fn search_paced(bookmarks: &[Bookmark], query: &str, pace: &mut Pace) -> Vec<(usize, u32)> {
    let tokens = tokens_of(query);
    let mut scored = Vec::new();
    for (idx, bookmark) in bookmarks.iter().enumerate() {
        if idx > 0 && idx % SEARCH_BATCH == 0 {
            pace.spend(SEARCH_BATCH * 64).await;
        }
        if let Some(score) = score_bookmark(bookmark, &tokens) {
            scored.push((idx, score));
        }
    }
    sort_ranked(bookmarks, &mut scored);
    scored
}
