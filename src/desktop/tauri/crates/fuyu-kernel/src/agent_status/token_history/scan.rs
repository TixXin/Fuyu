use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

use ruzstd::decoding::StreamingDecoder;

use super::super::cost::{
    entries::{claude_entry, codex_entry, ClaudeState, CodexState},
    ledger::{is_zst, modified_millis, read_capped_line, Kind, MAX_ARCHIVE_BYTES, MAX_LINE_BYTES},
    listed_files,
};
use super::store::{local_date_key, FileRecord, HistoryStore, TokenCounts, TokenSource};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMeta {
    pub path: PathBuf,
    pub key: String,
    pub source: TokenSource,
    pub len: u64,
    pub mtime_ms: i64,
}

fn map_source(kind: Kind) -> TokenSource {
    match kind {
        Kind::Claude => TokenSource::Claude,
        Kind::Codex => TokenSource::Codex,
    }
}

pub fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

pub fn discover_files(home_dir: &Path, cutoff_ms: i64, max_files: usize) -> Vec<FileMeta> {
    let mut found = Vec::new();
    for (path, kind) in listed_files(home_dir, cutoff_ms) {
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        let Some(mtime_ms) = modified_millis(&metadata) else {
            continue;
        };
        if mtime_ms < cutoff_ms {
            continue;
        }
        found.push(FileMeta {
            key: path_key(&path),
            path,
            source: map_source(kind),
            len: metadata.len(),
            mtime_ms,
        });
    }
    if found.len() > max_files {
        found.sort_by(|a, b| b.mtime_ms.cmp(&a.mtime_ms).then_with(|| b.key.cmp(&a.key)));
        found.truncate(max_files);
    }
    found
}

fn parse_reader(
    mut reader: impl BufRead,
    source: TokenSource,
    cutoff_date: &str,
    compressed: bool,
) -> std::io::Result<BTreeMap<String, TokenCounts>> {
    let mut days: BTreeMap<String, TokenCounts> = BTreeMap::new();
    let mut claude_state = ClaudeState::default();
    let mut codex_state = CodexState::default();
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        let (read, ended) = read_capped_line(&mut reader, &mut bytes, MAX_LINE_BYTES)?;
        if read == 0 || (!ended && !compressed) {
            break;
        }
        let line = String::from_utf8_lossy(&bytes);
        let entry = match source {
            TokenSource::Claude => claude_entry(&mut claude_state, &line),
            TokenSource::Codex => codex_entry(&mut codex_state, &line),
        };
        let Some(entry) = entry else {
            continue;
        };
        if let Some(key) = entry.key {
            if !seen_keys.insert(key) {
                continue;
            }
        }
        let Some(date) = local_date_key(entry.at_ms) else {
            continue;
        };
        if date.as_str() < cutoff_date {
            continue;
        }
        let counts = TokenCounts {
            input: entry.tokens.input,
            output: entry.tokens.output,
            cache_write: entry.tokens.cache_write.saturating_add(entry.tokens.cache_write_hour),
            cache_read: entry.tokens.cache_read,
        };
        if !counts.is_empty() {
            days.entry(date).or_default().add_assign(counts);
        }
    }
    Ok(days)
}

pub fn parse_file(
    path: &Path,
    source: TokenSource,
    cutoff_date: &str,
) -> std::io::Result<BTreeMap<String, TokenCounts>> {
    let file = File::open(path)?;
    if is_zst(path) {
        let Ok(decoder) = StreamingDecoder::new(file) else {
            return Ok(BTreeMap::new());
        };
        return parse_reader(
            BufReader::new(decoder.take(MAX_ARCHIVE_BYTES)),
            source,
            cutoff_date,
            true,
        );
    }
    parse_reader(
        BufReader::with_capacity(256 * 1024, file),
        source,
        cutoff_date,
        false,
    )
}

pub fn needs_parse(store: &HistoryStore, file: &FileMeta) -> bool {
    match store.files.get(&file.key) {
        Some(existing) => {
            existing.source != file.source
                || existing.len != file.len
                || existing.mtime_ms != file.mtime_ms
        }
        None => true,
    }
}

pub fn parse_batch(batch: &[FileMeta], cutoff_date: &str) -> Vec<(String, FileRecord)> {
    let mut parsed = Vec::with_capacity(batch.len());
    for file in batch {
        if let Ok(days) = parse_file(&file.path, file.source, cutoff_date) {
            parsed.push((
                file.key.clone(),
                FileRecord {
                    source: file.source,
                    len: file.len,
                    mtime_ms: file.mtime_ms,
                    days,
                },
            ));
        }
    }
    parsed
}

#[cfg(test)]
pub fn sync_store(
    store: &mut HistoryStore,
    home_dir: &Path,
    now_ms: i64,
    max_files: usize,
) -> usize {
    use chrono::Local;
    use super::store::{cutoff_date_key, cutoff_millis, format_date, local_date};
    let today = local_date(now_ms).unwrap_or_else(|| Local::now().date_naive());
    let today_key = format_date(today);
    let cutoff = cutoff_date_key(today);
    let cutoff_ms = cutoff_millis(today);
    let files = discover_files(home_dir, cutoff_ms, max_files);
    let active: HashSet<String> = files.iter().map(|file| file.key.clone()).collect();
    let changed: Vec<FileMeta> = files
        .into_iter()
        .filter(|file| needs_parse(store, file))
        .collect();
    let parsed_count = changed.len();
    for (key, record) in parse_batch(&changed, &cutoff) {
        store.upsert_file(key, record);
    }
    store.remove_missing_files(&active, &today_key);
    store.prune(today, max_files);
    store.updated_at = now_ms;
    parsed_count
}
