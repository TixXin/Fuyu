use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use ruzstd::decoding::StreamingDecoder;

use super::entries::{claude_entry, codex_entry, ClaudeState, CodexState, Entry};

const MAX_DEPTH: usize = 8;
pub(in crate::agent_status) const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
pub(in crate::agent_status) const MAX_LINE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::agent_status) enum Kind {
    Claude,
    Codex,
}

#[derive(Default)]
struct FileLedger {
    offset: u64,
    entries: Vec<Entry>,
    claude: ClaudeState,
    codex: CodexState,
}

#[derive(Default)]
pub(super) struct Ledger {
    files: HashMap<PathBuf, FileLedger>,
}

pub(in crate::agent_status) fn is_zst(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "zst")
}

fn is_log(path: &Path, compressed: bool) -> bool {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("jsonl") => true,
        Some("zst") if compressed => path.file_stem().is_some_and(|stem| Path::new(stem).extension().is_some_and(|inner| inner == "jsonl")) && !path.with_extension("").exists(),
        _ => false,
    }
}

pub(in crate::agent_status) fn modified_millis(metadata: &fs::Metadata) -> Option<i64> {
    let since = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

pub(super) fn jsonl_files(root: &Path, since_ms: i64, compressed: bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if depth < MAX_DEPTH {
                    pending.push((path, depth + 1));
                }
            } else if kind.is_file() && is_log(&path, compressed) && entry.metadata().ok().and_then(|metadata| modified_millis(&metadata)).is_some_and(|at| at >= since_ms) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

pub(in crate::agent_status) fn read_capped_line(reader: &mut impl BufRead, bytes: &mut Vec<u8>, cap: u64) -> std::io::Result<(usize, bool)> {
    let mut read = reader.by_ref().take(cap).read_until(b'\n', bytes)?;
    let mut ended = bytes.last() == Some(&b'\n');
    if !ended && read as u64 == cap {
        bytes.clear();
        let mut rest = Vec::new();
        loop {
            rest.clear();
            let more = reader.by_ref().take(64 * 1024).read_until(b'\n', &mut rest)?;
            read += more;
            if more == 0 || rest.last() == Some(&b'\n') {
                ended = more > 0;
                break;
            }
        }
    }
    Ok((read, ended))
}

fn read_lines(mut reader: impl BufRead, kind: Kind, ledger: &mut FileLedger, compressed: bool) -> std::io::Result<u64> {
    let mut consumed = 0;
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        let (read, ended) = read_capped_line(&mut reader, &mut bytes, MAX_LINE_BYTES)?;
        if read == 0 || (!ended && !compressed) {
            break;
        }
        consumed += read as u64;
        let line = String::from_utf8_lossy(&bytes);
        let entry = match kind {
            Kind::Claude => claude_entry(&mut ledger.claude, &line),
            Kind::Codex => codex_entry(&mut ledger.codex, &line),
        };
        ledger.entries.extend(entry);
    }
    Ok(consumed)
}

fn read_from(path: &Path, kind: Kind, ledger: &mut FileLedger) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let compressed = is_zst(path);
    if length < ledger.offset || (compressed && length != ledger.offset) {
        *ledger = FileLedger::default();
    }
    if length == ledger.offset {
        return Ok(());
    }
    if compressed {
        if let Ok(decoder) = StreamingDecoder::new(file) {
            let _ = read_lines(BufReader::new(decoder.take(MAX_ARCHIVE_BYTES)), kind, ledger, true);
        }
        ledger.offset = length;
        return Ok(());
    }
    file.seek(SeekFrom::Start(ledger.offset))?;
    let consumed = read_lines(BufReader::with_capacity(256 * 1024, file), kind, ledger, false)?;
    ledger.offset += consumed;
    Ok(())
}

impl Ledger {
    pub(super) fn update(&mut self, files: &[(PathBuf, Kind)], keep_after_ms: i64) {
        self.files.retain(|path, _| files.iter().any(|(listed, _)| listed == path));
        for (path, kind) in files {
            let ledger = self.files.entry(path.clone()).or_default();
            if let Err(error) = read_from(path, *kind, ledger) {
                eprintln!("Failed to read the agent log {}: {error}", path.display());
            }
            ledger.entries.retain(|entry| entry.at_ms >= keep_after_ms);
        }
    }

    pub(super) fn entries(&self, kind: Kind, files: &[(PathBuf, Kind)]) -> Vec<&Entry> {
        let mut entries: Vec<&Entry> = files
            .iter()
            .filter(|(_, listed)| *listed == kind)
            .filter_map(|(path, _)| self.files.get(path))
            .flat_map(|ledger| ledger.entries.iter())
            .collect();
        entries.sort_by_key(|entry| entry.at_ms);
        entries
    }
}
