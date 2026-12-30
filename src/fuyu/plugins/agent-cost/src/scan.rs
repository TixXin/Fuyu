use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use fuyu_plugin::{Failure, api::Caller, collect};
use fuyu_system_base::{
    Content,
    timer::{Pace, Timer},
};
use serde_json::{Value, json};

use crate::{
    day::{Periods, cutoff_date_key, cutoff_ms, local_date_key, periods},
    entries::AgentSource,
    history::{KEEP_DAYS, MAX_FILE_ENTRIES, MAX_HISTORY_BYTES},
    index::{Index, TrackedFile, keep_recent_cutoff},
    services::{Disk, Runner, TreeScan},
};

pub const MAX_LINE_BYTES: u64 = 32 * 1024 * 1024;
pub const READ_CHUNK: u64 = 256 * 1024;
pub const SCAN_BATCH_SIZE: usize = 24;
const MAX_TREE_DEPTH: u32 = 8;

#[derive(Clone, Debug)]
pub struct ScanOptions {
    pub claude_on: bool,
    pub codex_on: bool,
    pub claude_dir: String,
    pub codex_dir: String,
    pub now_ms: i64,
    pub offset_min: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredFile {
    pub path: String,
    pub source: AgentSource,
    pub size: u64,
    pub mtime_ms: i64,
}

#[derive(Debug)]
pub struct ScanOutcome {
    pub index: Index,
    pub changed: bool,
    pub parsed_files: usize,
    pub problem: Option<String>,
    pub skipped_compressed: bool,
}

pub fn slashes(path: &str) -> String {
    let normalized = path.trim().replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.ends_with(':') || trimmed.is_empty() {
        normalized
    } else {
        trimmed.to_owned()
    }
}

pub fn join_path(folder: &str, child: &str) -> String {
    format!("{}/{child}", folder.trim_end_matches('/'))
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || path.get(1..3) == Some(":/")
}

pub fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(index, ch)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                ch == '-'
            } else {
                ch.is_ascii_hexdigit()
            }
        })
}

pub fn session_key(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    if name.is_empty() {
        return None;
    }
    let without_zst = name.strip_suffix(".zst").unwrap_or(name);
    let stem = without_zst.strip_suffix(".jsonl").unwrap_or(without_zst);
    let tail = stem.len().checked_sub(36).and_then(|start| stem.get(start..));
    Some(
        tail.filter(|id| is_uuid(id))
            .map_or_else(|| without_zst.to_owned(), str::to_ascii_lowercase),
    )
}

pub fn is_zst(path: &str) -> bool {
    path.ends_with(".jsonl.zst")
}

pub fn is_plain_jsonl(path: &str) -> bool {
    path.ends_with(".jsonl")
}

async fn read_env_vars(process: &dyn Runner) -> BTreeMap<String, String> {
    let wanted = ["CLAUDE_CONFIG_DIR", "CODEX_HOME", "HOME", "USERPROFILE"];
    let Ok(env) = process.login_env(Caller::default(), ()).await else {
        return BTreeMap::new();
    };
    let Some(map) = env.as_object() else {
        return BTreeMap::new();
    };
    map.iter()
        .filter_map(|(name, value)| {
            let upper = name.to_ascii_uppercase();
            wanted.contains(&upper.as_str()).then(|| Some((upper, value.as_str()?.to_owned())))?
        })
        .collect()
}

pub fn claude_roots(home: &str, setting: &str, env_var: Option<&str>) -> Vec<String> {
    if !setting.trim().is_empty() {
        return vec![join_path(&slashes(setting), "projects")];
    }
    let configured: Vec<String> = env_var
        .map(|raw| {
            raw.split(',')
                .map(slashes)
                .filter(|dir| !dir.is_empty() && is_absolute(dir))
                .collect()
        })
        .unwrap_or_default();
    let bases = if configured.is_empty() {
        if home.is_empty() {
            Vec::new()
        } else {
            vec![
                join_path(home, ".config/claude"),
                join_path(home, ".claude"),
            ]
        }
    } else {
        configured
    };
    bases
        .into_iter()
        .map(|base| join_path(&base, "projects"))
        .collect()
}

pub fn codex_base(home: &str, setting: &str, env_var: Option<&str>) -> Option<String> {
    if !setting.trim().is_empty() {
        return Some(slashes(setting));
    }
    if let Some(from_env) = env_var.map(slashes).filter(|dir| is_absolute(dir)) {
        return Some(from_env);
    }
    (!home.is_empty()).then(|| join_path(home, ".codex"))
}

struct FoundEntry {
    path: String,
    size: u64,
    modified_ms: u64,
}

async fn walk_root(
    scan: &dyn TreeScan,
    root: &str,
    include: &[&str],
    since_ms: u64,
) -> Result<Vec<FoundEntry>, Failure> {
    let request = json!({
        "path": root,
        "include": include,
        "exclude": [],
        "modifiedSinceMs": since_ms,
        "maxDepth": MAX_TREE_DEPTH,
        "folders": false
    });
    let (out, heard) = collect::<Value>();
    match scan.tree(Caller::default(), request, out).await {
        Ok(()) => {
            let mut entries = Vec::new();
            for page in heard.take()? {
                let Some(arr) = page["entries"].as_array() else {
                    continue;
                };
                for item in arr {
                    if item["dir"].as_bool().unwrap_or(false)
                        || item["link"].as_bool().unwrap_or(false)
                    {
                        continue;
                    }
                    let Some(rel) = item["path"].as_str() else {
                        continue;
                    };
                    entries.push(FoundEntry {
                        path: rel.to_owned(),
                        size: item["size"].as_u64().unwrap_or(0),
                        modified_ms: item["modifiedMs"].as_u64().unwrap_or(0),
                    });
                }
            }
            Ok(entries)
        }
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(Vec::new()),
        Err(failure) => Err(failure),
    }
}

pub async fn discover_files(
    fs: &dyn Disk,
    scan: &dyn TreeScan,
    process: &dyn Runner,
    options: &ScanOptions,
    since_ms: i64,
    skipped_compressed: &mut bool,
) -> Result<Vec<DiscoveredFile>, Failure> {
    let known = fs.known_dirs(Caller::default(), ()).await.unwrap_or_default();
    let known_home = known["home"].as_str();
    let need_env = (options.claude_on && options.claude_dir.trim().is_empty())
        || (options.codex_on && options.codex_dir.trim().is_empty())
        || known_home.is_none();
    let env = if need_env {
        read_env_vars(process).await
    } else {
        BTreeMap::new()
    };
    let home = known_home
        .or_else(|| env.get("HOME").map(String::as_str))
        .or_else(|| env.get("USERPROFILE").map(String::as_str))
        .map(slashes)
        .unwrap_or_default();
    let since_u64 = u64::try_from(since_ms.max(0)).unwrap_or(0);
    let mut found: Vec<DiscoveredFile> = Vec::new();
    let mut first_error: Option<Failure> = None;

    if options.claude_on {
        for root in claude_roots(
            &home,
            &options.claude_dir,
            env.get("CLAUDE_CONFIG_DIR").map(String::as_str),
        ) {
            match walk_root(scan, &root, &["*.jsonl"], since_u64).await {
                Ok(branches) => {
                    for branch in branches {
                        let full = join_path(&root, &branch.path);
                        let mtime = i64::try_from(branch.modified_ms).unwrap_or(i64::MAX);
                        if mtime >= since_ms && is_plain_jsonl(&full) {
                            found.push(DiscoveredFile {
                                path: full,
                                source: AgentSource::Claude,
                                size: branch.size,
                                mtime_ms: mtime,
                            });
                        }
                    }
                }
                Err(err) if first_error.is_none() => first_error = Some(err),
                Err(_) => {}
            }
        }
    }

    if options.codex_on
        && let Some(base) = codex_base(
            &home,
            &options.codex_dir,
            env.get("CODEX_HOME").map(String::as_str),
        )
    {
        let sessions_dir = join_path(&base, "sessions");
        let mut live_keys = BTreeSet::new();
        match walk_root(scan, &sessions_dir, &["*.jsonl"], since_u64).await {
            Ok(branches) => {
                for branch in branches {
                    let full = join_path(&sessions_dir, &branch.path);
                    let mtime = i64::try_from(branch.modified_ms).unwrap_or(i64::MAX);
                    if mtime >= since_ms && is_plain_jsonl(&full) {
                        if let Some(key) = session_key(&full) {
                            live_keys.insert(key);
                        }
                        found.push(DiscoveredFile {
                            path: full,
                            source: AgentSource::Codex,
                            size: branch.size,
                            mtime_ms: mtime,
                        });
                    }
                }
            }
            Err(err) if first_error.is_none() => first_error = Some(err),
            Err(_) => {}
        }

        let archive_dir = join_path(&base, "archived_sessions");
        match walk_root(scan, &archive_dir, &["*.jsonl", "*.jsonl.zst"], since_u64).await {
            Ok(mut branches) => {
                branches.sort_by(|a, b| {
                    is_zst(&a.path)
                        .cmp(&is_zst(&b.path))
                        .then_with(|| a.path.cmp(&b.path))
                });
                let mut archived_keys = BTreeSet::new();
                for branch in branches {
                    let full = join_path(&archive_dir, &branch.path);
                    let mtime = i64::try_from(branch.modified_ms).unwrap_or(i64::MAX);
                    if mtime < since_ms {
                        continue;
                    }
                    let Some(key) = session_key(&full) else {
                        continue;
                    };
                    if live_keys.contains(&key) || !archived_keys.insert(key) {
                        continue;
                    }
                    if is_plain_jsonl(&full) {
                        found.push(DiscoveredFile {
                            path: full,
                            source: AgentSource::Codex,
                            size: branch.size,
                            mtime_ms: mtime,
                        });
                    } else if is_zst(&full) {
                        *skipped_compressed = true;
                    }
                }
            }
            Err(err) if first_error.is_none() => first_error = Some(err),
            Err(_) => {}
        }
    }

    if found.is_empty()
        && let Some(err) = first_error
    {
        return Err(err);
    }

    found.sort_by(|a, b| a.path.cmp(&b.path));
    found.dedup_by(|a, b| a.path == b.path);
    if found.len() > MAX_FILE_ENTRIES {
        found.sort_by(|a, b| {
            b.mtime_ms
                .cmp(&a.mtime_ms)
                .then_with(|| b.path.cmp(&a.path))
        });
        found.truncate(MAX_FILE_ENTRIES);
        found.sort_by(|a, b| a.path.cmp(&b.path));
    }
    Ok(found)
}

pub fn needs_read(existing: Option<&TrackedFile>, file: &DiscoveredFile) -> bool {
    match existing {
        None => true,
        Some(tracked) => {
            tracked.source != file.source
                || tracked.size != file.size
                || tracked.mtime_ms != file.mtime_ms
        }
    }
}

pub async fn read_file_incremental(
    fs: &dyn Disk,
    file: &DiscoveredFile,
    tracked: &mut TrackedFile,
    cutoff_date: &str,
    keep_recent_after_ms: i64,
    offset_min: i32,
    pace: &mut Pace,
) -> Result<bool, Failure> {
    if tracked.source != file.source || file.size < tracked.offset {
        *tracked = TrackedFile {
            source: file.source,
            ..TrackedFile::default()
        };
    }
    if tracked.size == file.size && tracked.mtime_ms == file.mtime_ms {
        return Ok(false);
    }
    if tracked.offset == file.size {
        tracked.mtime_ms = file.mtime_ms;
        tracked.size = file.size;
        return Ok(true);
    }

    let mut fetch_at = tracked.offset;
    let mut line_start = tracked.offset;
    let mut buf: Vec<u8> = Vec::new();
    let mut line_len = 0_u64;
    let mut oversized = false;

    while fetch_at < file.size {
        let want = (file.size - fetch_at).min(READ_CHUNK);
        let contents = fs
            .read(
                Caller::default(),
                json!({
                    "path": file.path,
                    "offset": fetch_at,
                    "length": want,
                    "blob": false
                }),
            )
            .await?;
        let piece = match contents.content {
            Content::Bytes(bytes) => bytes.0,
            Content::Text(text) => text.into_bytes(),
            Content::Blob(_) => Vec::new(),
        };
        if piece.is_empty() {
            break;
        }
        pace.spend(piece.len()).await;

        let mut slice = piece.as_slice();
        let mut pos = fetch_at;
        while !slice.is_empty() {
            if let Some(nl) = slice.iter().position(|&b| b == b'\n') {
                let part = &slice[..nl];
                let next_pos = pos + (nl as u64) + 1;
                if !oversized && line_len.saturating_add(part.len() as u64) <= MAX_LINE_BYTES {
                    if buf.is_empty() {
                        let trimmed = part.strip_suffix(b"\r").unwrap_or(part);
                        let trimmed = if line_start == 0 {
                            trimmed.strip_prefix(b"\xef\xbb\xbf").unwrap_or(trimmed)
                        } else {
                            trimmed
                        };
                        let text = String::from_utf8_lossy(trimmed);
                        tracked.feed_line(&text, cutoff_date, keep_recent_after_ms, offset_min);
                    } else {
                        buf.extend_from_slice(part);
                        if buf.last() == Some(&b'\r') {
                            buf.pop();
                        }
                        let raw = if line_start == 0 {
                            buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf)
                        } else {
                            &buf
                        };
                        let text = String::from_utf8_lossy(raw);
                        tracked.feed_line(&text, cutoff_date, keep_recent_after_ms, offset_min);
                    }
                }
                buf.clear();
                let cap_limit = (READ_CHUNK as usize) * 2;
                if buf.capacity() > cap_limit {
                    buf.shrink_to(READ_CHUNK as usize);
                }
                line_len = 0;
                oversized = false;
                line_start = next_pos;
                pos = next_pos;
                slice = &slice[nl + 1..];
            } else {
                line_len = line_len.saturating_add(slice.len() as u64);
                if line_len > MAX_LINE_BYTES {
                    oversized = true;
                    buf.clear();
                    buf.shrink_to_fit();
                } else if !oversized {
                    buf.extend_from_slice(slice);
                }
                break;
            }
        }
        fetch_at = fetch_at.saturating_add(piece.len() as u64);
    }

    tracked.offset = line_start;
    tracked.size = file.size;
    tracked.mtime_ms = file.mtime_ms;
    Ok(true)
}

pub async fn run_scan(
    fs: Arc<dyn Disk>,
    scan: Arc<dyn TreeScan>,
    process: Arc<dyn Runner>,
    timer: Arc<dyn Timer>,
    mut index: Index,
    options: ScanOptions,
) -> ScanOutcome {
    let today = local_date_key(options.now_ms, options.offset_min);
    let cutoff_date = cutoff_date_key(&today, KEEP_DAYS);
    let since_ms = cutoff_ms(&today, KEEP_DAYS, options.offset_min);
    let current_periods: Periods = periods(options.now_ms, options.offset_min);
    let keep_recent = keep_recent_cutoff(current_periods);

    if !options.claude_on && !options.codex_on {
        return ScanOutcome {
            index,
            changed: false,
            parsed_files: 0,
            problem: None,
            skipped_compressed: false,
        };
    }

    let mut skipped_compressed = false;
    let found = discover_files(&*fs, &*scan, &*process, &options, since_ms, &mut skipped_compressed).await;
    let files = match found {
        Ok(files) => files,
        Err(failure) => {
            return ScanOutcome {
                index,
                changed: false,
                parsed_files: 0,
                problem: Some(failure.message),
                skipped_compressed,
            };
        }
    };

    let active: BTreeSet<String> = files.iter().map(|f| f.path.clone()).collect();
    let to_read: Vec<DiscoveredFile> = files
        .into_iter()
        .filter(|file| needs_read(index.files.get(&file.path).map(Arc::as_ref), file))
        .collect();

    let mut pace = Pace::new(timer);
    let mut dirty = false;
    let mut parsed_files = 0_usize;
    let mut read_error: Option<String> = None;

    for (batch_idx, batch) in to_read.chunks(SCAN_BATCH_SIZE).enumerate() {
        if batch_idx > 0 {
            pace.rest().await;
        }
        for file in batch {
            let mut tracked = index
                .files
                .get(&file.path)
                .map(|known| TrackedFile::clone(known))
                .unwrap_or_else(|| TrackedFile {
                    source: file.source,
                    ..TrackedFile::default()
                });
            match read_file_incremental(
                &*fs,
                file,
                &mut tracked,
                &cutoff_date,
                keep_recent,
                options.offset_min,
                &mut pace,
            )
            .await
            {
                Ok(changed) => {
                    if changed {
                        parsed_files += 1;
                        dirty = true;
                    }
                    index.upsert_file(file.path.clone(), tracked);
                }
                Err(failure) if read_error.is_none() => {
                    read_error = Some(failure.message);
                }
                Err(_) => {}
            }
        }
    }

    let active_with_disabled: BTreeSet<String> = index
        .files
        .iter()
        .filter(|(_, tracked)| match tracked.source {
            AgentSource::Claude => !options.claude_on,
            AgentSource::Codex => !options.codex_on,
        })
        .map(|(path, _)| path.clone())
        .chain(active)
        .collect();

    let removed = index.remove_missing_files(&active_with_disabled, &today);
    let pruned = index.prune(&today, keep_recent, MAX_FILE_ENTRIES, MAX_HISTORY_BYTES);
    let changed = dirty || removed || pruned;
    if changed {
        index.updated_at = options.now_ms;
    }

    let problem = if parsed_files == 0 && index.days.is_empty() && index.files.is_empty() {
        read_error
    } else {
        None
    };

    ScanOutcome {
        index,
        changed,
        parsed_files,
        problem,
        skipped_compressed,
    }
}
