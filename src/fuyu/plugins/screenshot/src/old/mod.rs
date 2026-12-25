mod settings;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::timer::{Pace, Timer, TimerV1};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_capture::pick::Style;
use fuyu_system_data::fs::{At, Contents, Entry as DirEntry, Fs, FsV1, Kind, Put, Read, Remove};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Image, ImageV1, Probe};
use fuyu_system_legacy::{Legacy, LegacyV1, Wanted};
use serde::Deserialize;
use serde_json::Value;

pub use self::settings::{Choices, carried, filename_time_ms};
use self::settings::{
    DEFAULT_COLOR_HEX, ISLAND_SETTINGS_KEY, PIECE, int_of, no_history_in_settings_file,
    read_limited_text,
};
use crate::history::{Entry, FOLDER, MAX_TEXT, MOST, numbered_name};
use crate::{Act, Screenshot};

const SHOTS_DIR: &str = "screenshots";
const KEPT_DIR: &str = "screenshots/kept";
const WORDS_SUFFIX: &str = ".words.json";
const MAX_WORDS_BYTES: u64 = 4 << 20;
const BATCH: usize = 8;
const DAY_MS: u64 = 86_400_000;

#[derive(Clone, Debug)]
pub struct Candidate {
    pub keys: Vec<String>,
    pub name: String,
    pub png_path: String,
    pub words_path: Option<String>,
    pub at_ms: u64,
    pub size: u64,
    pub kept: bool,
}

pub enum Planned {
    Wait,
    Ready {
        adopted: BTreeMap<String, Value>,
        collapsed_hints: bool,
        custom_color: Option<u32>,
        candidates: Vec<Candidate>,
    },
}

pub struct ImportedOne {
    pub keys: Vec<String>,
    pub entry: Entry,
}

#[derive(Default)]
pub struct BatchOutcome {
    pub done: Vec<ImportedOne>,
    pub skipped_keys: Vec<String>,
    pub damaged: usize,
    pub io_error: Option<String>,
}

#[derive(Deserialize)]
struct OldWord {
    text: String,
}

async fn list_dir(fs: &dyn Fs, path: String) -> Result<Vec<DirEntry>, Failure> {
    match fs.list(Caller::default(), At { path }).await {
        Ok(listing) => Ok(listing.entries),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(Vec::new()),
        Err(failure) => Err(failure),
    }
}

fn clean_file_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\'])
}

fn png_stem(name: &str) -> Option<&str> {
    if !clean_file_name(name) || name.len() <= 4 {
        return None;
    }
    let (stem, ext) = name.split_at(name.len() - 4);
    ext.eq_ignore_ascii_case(".png").then_some(stem)
}

fn words_map(dir: &str, entries: &[DirEntry]) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for entry in entries {
        if entry.kind != Kind::File || !clean_file_name(&entry.name) || entry.name.len() <= WORDS_SUFFIX.len() {
            continue;
        }
        let lower = entry.name.to_ascii_lowercase();
        if let Some(stem) = lower.strip_suffix(WORDS_SUFFIX) {
            found.insert(stem.to_owned(), format!("{dir}/{}", entry.name));
        }
    }
    found
}

#[derive(Clone, Copy)]
struct Clock {
    now_ms: u64,
    local_ms: u64,
}

fn entry_at_ms(entry: &DirEntry, clock: Clock) -> u64 {
    entry
        .modified_ms
        .and_then(|ms| u64::try_from(ms).ok())
        .filter(|ms| *ms > 0)
        .or_else(|| filename_time_ms(&entry.name, clock.now_ms, clock.local_ms))
        .unwrap_or(clock.now_ms)
}

fn gather_candidates(
    home: &str,
    shots_entries: &[DirEntry],
    kept_entries: &[DirEntry],
    history_days: u32,
    clock: Clock,
    already_imported: &BTreeSet<String>,
) -> Vec<Candidate> {
    let shots_dir = format!("{home}/{SHOTS_DIR}");
    let kept_dir = format!("{home}/{KEPT_DIR}");
    let shots_words = words_map(&shots_dir, shots_entries);
    let kept_words = words_map(&kept_dir, kept_entries);

    let mut kept_by_lower: BTreeMap<String, (&DirEntry, u64)> = BTreeMap::new();
    for entry in kept_entries {
        if entry.kind == Kind::File && png_stem(&entry.name).is_some() {
            kept_by_lower.insert(entry.name.to_ascii_lowercase(), (entry, entry_at_ms(entry, clock)));
        }
    }

    let mut regular = Vec::new();
    let mut kept = Vec::new();

    for entry in shots_entries {
        let Some(stem) = (entry.kind == Kind::File).then(|| png_stem(&entry.name)).flatten() else {
            continue;
        };
        let lower_name = entry.name.to_ascii_lowercase();
        let lower_stem = stem.to_ascii_lowercase();
        let at_ms = entry_at_ms(entry, clock);
        let words_path = shots_words.get(&lower_stem).or_else(|| kept_words.get(&lower_stem)).cloned();
        let shot_key = format!("shots/{}", entry.name);

        let same_in_kept = kept_by_lower
            .get(&lower_name)
            .is_some_and(|(kept_entry, _)| entry.size > 0 && kept_entry.size == entry.size);

        if same_in_kept && let Some((kept_entry, _)) = kept_by_lower.remove(&lower_name) {
            let kept_key = format!("kept/{}", kept_entry.name);
            kept.push(Candidate {
                keys: vec![shot_key, kept_key],
                name: entry.name.clone(),
                png_path: format!("{kept_dir}/{}", kept_entry.name),
                words_path,
                at_ms,
                size: kept_entry.size,
                kept: true,
            });
        } else {
            regular.push(Candidate {
                keys: vec![shot_key],
                name: entry.name.clone(),
                png_path: format!("{shots_dir}/{}", entry.name),
                words_path,
                at_ms,
                size: entry.size,
                kept: false,
            });
        }
    }

    for (_, (entry, at_ms)) in kept_by_lower {
        let Some(stem) = png_stem(&entry.name) else {
            continue;
        };
        let lower_stem = stem.to_ascii_lowercase();
        let words_path = kept_words.get(&lower_stem).or_else(|| shots_words.get(&lower_stem)).cloned();
        kept.push(Candidate {
            keys: vec![format!("kept/{}", entry.name)],
            name: entry.name.clone(),
            png_path: format!("{kept_dir}/{}", entry.name),
            words_path,
            at_ms,
            size: entry.size,
            kept: true,
        });
    }

    regular.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then_with(|| a.name.cmp(&b.name)));
    let oldest = (history_days > 0).then(|| clock.now_ms.saturating_sub(u64::from(history_days) * DAY_MS));
    regular.retain(|item| oldest.is_none_or(|min| item.at_ms >= min));
    regular.truncate(MOST);

    kept.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then_with(|| a.name.cmp(&b.name)));

    let mut combined = regular;
    combined.extend(kept);
    combined.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then_with(|| a.name.cmp(&b.name)));
    combined.retain(|item| !item.keys.iter().all(|key| already_imported.contains(key)));
    combined
}

async fn plan(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    clock: Clock,
    current_days: u32,
    already_imported: BTreeSet<String>,
) -> Result<Planned, Failure> {
    let settings = legacy.settings(Caller::default(), Wanted::default()).await?;
    if !settings.complete {
        return Ok(Planned::Wait);
    }
    let home = legacy
        .home(Caller::default(), ())
        .await?
        .path
        .map(|path| path.replace('\\', "/").trim_end_matches('/').to_owned())
        .filter(|path| !path.is_empty());

    let has_keys = settings.values.contains_key(ISLAND_SETTINGS_KEY)
        || settings.values.keys().any(|key| key.starts_with("fuyu-screenshot-"));
    if home.is_none() && !has_keys {
        return Ok(Planned::Wait);
    }

    let no_history_put_back = match &home {
        Some(home) => no_history_in_settings_file(&*fs, home).await?,
        None => false,
    };
    let mut choices = carried(&settings.values, no_history_put_back);
    let written = legacy.adopt_settings(Caller::default(), choices.settings.clone()).await?;
    choices.settings.retain(|key, _| written.contains(key));

    let history_days = choices
        .settings
        .get("historyDays")
        .and_then(|v| int_of(Some(v)))
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(current_days);

    let candidates = match &home {
        Some(home) => {
            let shots_entries = list_dir(&*fs, format!("{home}/{SHOTS_DIR}")).await?;
            let kept_entries = list_dir(&*fs, format!("{home}/{KEPT_DIR}")).await?;
            gather_candidates(home, &shots_entries, &kept_entries, history_days, clock, &already_imported)
        }
        None => Vec::new(),
    };

    Ok(Planned::Ready {
        adopted: choices.settings,
        collapsed_hints: choices.collapsed_hints,
        custom_color: choices.custom_color,
        candidates,
    })
}

pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (width > 0 && height > 0).then_some((width, height))
}

fn valid_header(bytes: &[u8], total_size: u64) -> bool {
    if bytes.is_empty() || total_size == 0 {
        return false;
    }
    if bytes == b"\x89PNG\r\n\x1a\n" && total_size == 8 {
        return true;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return png_dimensions(bytes).is_some();
    }
    let jpeg = bytes.starts_with(&[0xFF, 0xD8, 0xFF]);
    let webp = bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    let gif = bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a");
    let bmp = bytes.len() >= 26 && bytes.starts_with(b"BM");
    jpeg || webp || gif || bmp
}

fn is_wide(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF)
}

pub fn ocr_text(raw: &str) -> Option<String> {
    let lines: Vec<Vec<OldWord>> = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let mut out = Vec::new();
    for words in lines {
        let mut line = String::new();
        for word in words {
            let piece = word.text.trim();
            if piece.is_empty() {
                continue;
            }
            if let (Some(last), Some(first)) = (line.chars().last(), piece.chars().next())
                && !is_wide(last)
                && !is_wide(first)
            {
                line.push(' ');
            }
            line.push_str(piece);
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    Some(out.join("\n").chars().take(MAX_TEXT).collect())
}

async fn read_piece(fs: &dyn Fs, path: &str, offset: u64) -> Result<(Vec<u8>, u64), Failure> {
    let request = Read { path: path.to_owned(), offset, length: Some(PIECE), blob: false };
    match fs.read(Caller::default(), request).await? {
        Contents { content: Content::Bytes(Bytes(bytes)), size } => Ok((bytes, size)),
        Contents { content: Content::Text(text), size } => Ok((text.into_bytes(), size)),
        _ => Err(Failure::new(Failure::BAD_PARAMS, "unexpected content")),
    }
}

async fn same_file(
    fs: &dyn Fs,
    existing_path: &str,
    source_path: &str,
    first_chunk: &[u8],
    total_size: u64,
    pace: &mut Pace,
) -> Result<bool, Failure> {
    let (existing_first, existing_size) = match read_piece(fs, existing_path, 0).await {
        Ok(found) => found,
        Err(failure) if failure.code == Failure::NOT_FOUND => return Ok(true),
        Err(failure) => return Err(failure),
    };
    pace.spend(existing_first.len()).await;
    if existing_size != total_size || existing_first.as_slice() != first_chunk {
        return Ok(false);
    }
    let mut offset = first_chunk.len() as u64;
    while offset < total_size {
        let (left, _) = read_piece(fs, existing_path, offset).await?;
        let (right, _) = read_piece(fs, source_path, offset).await?;
        pace.spend(left.len().saturating_add(right.len())).await;
        if left != right || left.is_empty() {
            return Ok(false);
        }
        offset += left.len() as u64;
    }
    Ok(true)
}

async fn stream_copy(
    fs: &dyn Fs,
    source_path: &str,
    dest_path: &str,
    first_chunk: Vec<u8>,
    total_size: u64,
    pace: &mut Pace,
) -> Result<(), Failure> {
    let mut chunk = first_chunk;
    let mut done = 0_u64;
    loop {
        let length = chunk.len() as u64;
        let put = Put { path: dest_path.to_owned(), content: Content::Bytes(Bytes(chunk)) };
        let written = if done == 0 {
            fs.write(Caller::default(), put).await
        } else {
            fs.append(Caller::default(), put).await
        };
        if let Err(failure) = written {
            let _ = fs.remove(Caller::default(), Remove { path: dest_path.to_owned(), recursive: false, permanent: true }).await;
            return Err(failure);
        }
        pace.spend(usize::try_from(length).unwrap_or(usize::MAX)).await;
        done += length;
        if length == 0 || done >= total_size {
            return Ok(());
        }
        match read_piece(fs, source_path, done).await {
            Ok((next, _)) => chunk = next,
            Err(failure) => {
                let _ = fs.remove(Caller::default(), Remove { path: dest_path.to_owned(), recursive: false, permanent: true }).await;
                return Err(failure);
            }
        }
    }
}

async fn copy_batch(
    fs: Arc<dyn Fs>,
    image: Arc<dyn Image>,
    timer: Arc<dyn Timer>,
    batch: Vec<Candidate>,
    mut known: Vec<Entry>,
) -> BatchOutcome {
    let mut outcome = BatchOutcome::default();
    if batch.is_empty() {
        return outcome;
    }
    if let Err(failure) = fs.create_dir(Caller::default(), At { path: FOLDER.to_owned() }).await {
        outcome.io_error = Some(failure.code);
        return outcome;
    }
    let mut pace = Pace::new(timer);
    for candidate in batch {
        let (first_chunk, total_size) = match read_piece(&*fs, &candidate.png_path, 0).await {
            Ok(found) => found,
            Err(failure) if failure.code == Failure::NOT_FOUND => {
                outcome.skipped_keys.extend(candidate.keys);
                continue;
            }
            Err(failure) => {
                outcome.io_error = Some(failure.code);
                break;
            }
        };
        pace.spend(first_chunk.len()).await;

        if !valid_header(&first_chunk, total_size) {
            outcome.damaged += 1;
            outcome.skipped_keys.extend(candidate.keys);
            continue;
        }

        let target_name = if let Some(existing) = known.iter().find(|entry| entry.name.eq_ignore_ascii_case(&candidate.name)) {
            let existing_path = existing.file();
            match same_file(&*fs, &existing_path, &candidate.png_path, &first_chunk, total_size, &mut pace).await {
                Ok(true) => {
                    outcome.skipped_keys.extend(candidate.keys);
                    continue;
                }
                Ok(false) => {
                    let stem = png_stem(&candidate.name).unwrap_or("Fuyu");
                    numbered_name(&known, stem)
                }
                Err(failure) => {
                    outcome.io_error = Some(failure.code);
                    break;
                }
            }
        } else {
            candidate.name.clone()
        };

        let header_dims = png_dimensions(&first_chunk);
        let dest_path = format!("{FOLDER}/{target_name}");
        if let Err(failure) = stream_copy(&*fs, &candidate.png_path, &dest_path, first_chunk, total_size, &mut pace).await {
            outcome.io_error = Some(failure.code);
            break;
        }

        let dims = match header_dims {
            Some(dims) => Some(dims),
            None => match image.info(Caller::default(), Probe { source: Source::Path(dest_path.clone()) }).await {
                Ok(info) if info.width > 0 && info.height > 0 => Some((info.width, info.height)),
                _ => None,
            },
        };
        let Some((width, height)) = dims else {
            let _ = fs.remove(Caller::default(), Remove { path: dest_path, recursive: false, permanent: true }).await;
            outcome.damaged += 1;
            outcome.skipped_keys.extend(candidate.keys);
            continue;
        };

        let text = match &candidate.words_path {
            Some(words_path) => match read_limited_text(&*fs, words_path, MAX_WORDS_BYTES).await {
                Ok(Some(raw)) => {
                    pace.spend(raw.len()).await;
                    match ocr_text(&raw) {
                        Some(parsed) => Some(parsed),
                        None => {
                            outcome.damaged += 1;
                            None
                        }
                    }
                }
                Ok(None) => None,
                Err(failure) => {
                    let _ = fs.remove(Caller::default(), Remove { path: dest_path, recursive: false, permanent: true }).await;
                    outcome.io_error = Some(failure.code);
                    break;
                }
            },
            None => None,
        };

        let entry = Entry {
            name: target_name,
            at_ms: candidate.at_ms,
            width,
            height,
            text,
            kept: candidate.kept,
            ..Entry::default()
        };
        known.push(entry.clone());
        outcome.done.push(ImportedOne { keys: candidate.keys, entry });
    }
    pace.rest().await;
    outcome
}

impl Screenshot {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if self.imported || !self.old_queue.is_empty() {
            return;
        }
        let current_days: u32 = self.setting(cx, "historyDays");
        let work = plan(
            cx.service::<LegacyV1>(),
            cx.service::<FsV1>(),
            Clock { now_ms: cx.now_ms(), local_ms: cx.local_ms() },
            current_days,
            self.imported_files.clone(),
        );
        cx.run(work, Act::OldPlanned);
    }

    pub(crate) fn old_planned(&mut self, planned: Result<Planned, Failure>, cx: &mut Cx<Act>) {
        let (adopted, collapsed_hints, custom_color, candidates) = match planned {
            Ok(Planned::Wait) => {
                self.prune(cx);
                self.read_next(cx);
                return;
            }
            Ok(Planned::Ready { adopted, collapsed_hints, custom_color, candidates }) => {
                (adopted, collapsed_hints, custom_color, candidates)
            }
            Err(failure) => {
                eprintln!("the old screenshot settings could not be read: {}", failure.code);
                self.prune(cx);
                self.read_next(cx);
                return;
            }
        };

        self.adopted.extend(adopted);
        self.pending_adopted = self.adopted.clone();
        self.hints_setting = self.setting(cx, "shortcutPanel");
        if collapsed_hints && self.hints.is_none() && self.hints_setting {
            self.hints = Some(false);
        }
        self.style_setting = Some(self.configured_style(cx));
        let color_setting: String = self.setting(cx, "color");
        if let Some(rgb) = custom_color
            && self.style.is_none()
            && color_setting == DEFAULT_COLOR_HEX
        {
            self.style = Some(Style { color: rgb, ..self.configured_style(cx) });
        }
        self.claim_print_screen(cx);
        self.prune(cx);

        self.old_queue = candidates.into();
        self.next_old_batch(cx);
    }

    fn next_old_batch(&mut self, cx: &mut Cx<Act>) {
        if self.old_queue.is_empty() {
            self.imported = true;
            self.imported_files.clear();
            self.pending_adopted.clear();
            if self.brought {
                cx.start_afresh(true);
            }
            self.read_next(cx);
            return;
        }
        let count = BATCH.min(self.old_queue.len());
        let batch: Vec<Candidate> = self.old_queue.drain(..count).collect();
        let work = copy_batch(
            cx.service::<FsV1>(),
            cx.service::<ImageV1>(),
            cx.service::<TimerV1>(),
            batch,
            self.history.clone(),
        );
        cx.run(work, Act::OldBatch);
    }

    pub(crate) fn old_batch(&mut self, outcome: BatchOutcome, cx: &mut Cx<Act>) {
        if outcome.damaged > 0 {
            eprintln!("skipped {} damaged old screenshot files", outcome.damaged);
        }
        self.imported_files.extend(outcome.skipped_keys);
        for one in outcome.done {
            self.imported_files.extend(one.keys);
            self.brought = true;
            self.history.push(one.entry);
        }
        self.history.sort_by_key(|a| Reverse(a.at_ms));
        self.prune(cx);

        if let Some(code) = outcome.io_error {
            eprintln!("an old screenshot could not be read: {code}");
            self.old_queue.clear();
            self.read_next(cx);
            return;
        }
        self.next_old_batch(cx);
    }
}
