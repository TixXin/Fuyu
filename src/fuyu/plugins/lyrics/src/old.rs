use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::pieces::Text;
use fuyu_system_base::timer::{Pace, Timer, TimerV1};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{At, Contents, Entry, Kind, Put, Read};
use fuyu_system_legacy::Wanted;
use serde::de::{DeserializeSeed, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cache::{self, Hit, MAX_FILE_BYTES, MAX_KEPT, MISSING_MS};
use crate::disk::inside;
use crate::format::lrc;
use crate::matching::stable_hash;
use crate::offsets::{LIMIT_MS, MAX_PLAYERS, MAX_SONGS};
use crate::uses::{FileCalls, Fs, Legacy, LegacyCalls};
use crate::wishes::{DIM, color_of};
use crate::{Act, Lyrics};

const KEYS: [&str; 3] = ["fuyu-settings", "fuyu-lyrics-offsets", "fuyu-lyrics-source-offsets"];
const SETTINGS_KEY: &str = "fuyu-settings";
const SONG_OFFSETS_KEY: &str = "fuyu-lyrics-offsets";
const SOURCE_OFFSETS_KEY: &str = "fuyu-lyrics-source-offsets";
const PIECE: u64 = 1 << 20;
const MIN_PACE_BYTES: usize = 4096;
const OLD_MATCHER_VERSION: u8 = 5;
const APPLE_KEY: &str = "\u{1f}am";
const CHINESE_KEY: &str = "\u{1f}cn";
const GLOBAL_LIMIT_MS: f64 = 3_000.0;
const GRAIN_MS: f64 = 100.0;
const DIM_STEP: f64 = 5.0;

const BOOLS: [&str; 9] = [
    "lyricsOnline",
    "lyricsAppleMusic",
    "lyricsAdaptiveLead",
    "lyricsOnIsland",
    "lyricsKaraoke",
    "lyricsKaraokeFollow",
    "lyricsKaraokeGlow",
    "lyricsCoverColor",
    "lyricsIslandCenter",
];
const CHOICES: [(&str, &[&str]); 5] = [
    ("lyricsIslandPriority", &["lyrics", "agent"]),
    ("lyricsIntro", &["todo", "song", "note"]),
    ("lyricsKaraokeFallback", &["line", "none"]),
    ("lyricsKaraokeFill", &["smooth", "word"]),
    ("lyricsKaraokeColor", &["ink", "accent", "custom"]),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub settings: bool,
    pub secret: bool,
    pub cache: bool,
}

impl State {
    pub fn done(self) -> bool {
        self.settings && self.secret && self.cache
    }
}

#[derive(Default)]
pub struct Meta {
    pub home: Option<String>,
    pub settings_done: bool,
    pub secret_done: bool,
    pub secret_moved: bool,
    pub songs: Vec<(String, i64)>,
    pub players: Vec<(String, i64)>,
}

#[derive(Default)]
pub struct Cache {
    pub done: bool,
    pub brought: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldCacheEntry {
    key: String,
    lrc: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    translation: Option<String>,
    #[serde(default)]
    word_times: bool,
    #[serde(default)]
    words_first: bool,
    #[serde(default)]
    matcher_version: u8,
    fetched_at: u64,
}

fn clean_home(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let path = path.trim_end_matches('/');
    (!path.is_empty()).then(|| path.to_owned())
}

fn round_ms(value: &Value, limit: f64) -> Option<i64> {
    let number = value.as_f64().filter(|number| number.is_finite())?;
    let clamped = number.clamp(-limit, limit);
    Some((clamped / GRAIN_MS).round() as i64 * 100)
}

pub fn carried(settings: &Value) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    if let Some(folder) = settings["lyricsFolder"].as_str().map(str::trim).filter(|folder| !folder.is_empty()) {
        out.insert("lyricsFolder".to_owned(), Value::from(folder));
    }
    for key in BOOLS {
        if let Some(on) = settings[key].as_bool() {
            out.insert(key.to_owned(), Value::Bool(on));
        }
    }
    match &settings["lyricsChinese"] {
        Value::Bool(true) => {
            out.insert("lyricsChinese".to_owned(), Value::from("on"));
        }
        Value::Bool(false) => {
            out.insert("lyricsChinese".to_owned(), Value::from("off"));
        }
        Value::String(choice) if ["auto", "on", "off"].contains(&choice.as_str()) => {
            out.insert("lyricsChinese".to_owned(), Value::from(choice.as_str()));
        }
        _ => {}
    }
    if let Some(ms) = round_ms(&settings["lyricsOffsetMs"], GLOBAL_LIMIT_MS) {
        out.insert("lyricsOffsetMs".to_owned(), Value::from(ms));
    }
    if let Some(color) = settings["lyricsKaraokeCustomColor"].as_str().map(str::trim).filter(|color| color_of(color).is_some()) {
        out.insert("lyricsKaraokeCustomColor".to_owned(), Value::from(color.to_lowercase()));
    }
    if let Some(dim) = settings["lyricsKaraokeDim"].as_f64().filter(|dim| dim.is_finite()) {
        out.insert("lyricsKaraokeDim".to_owned(), Value::from(((dim / DIM_STEP).round() * DIM_STEP).clamp(DIM.0, DIM.1) as u8));
    }
    for (key, allowed) in CHOICES {
        if let Some(choice) = settings[key].as_str().filter(|choice| allowed.contains(choice)) {
            out.insert(key.to_owned(), Value::from(choice));
        }
    }
    out
}

struct OrderedOffsets {
    normalize_key: bool,
}

impl<'de> DeserializeSeed<'de> for OrderedOffsets {
    type Value = Vec<(String, i64)>;

    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for OrderedOffsets {
    type Value = Vec<(String, i64)>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object of offset values")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut out = Vec::new();
        while let Some((raw_key, value)) = map.next_entry::<String, Value>()? {
            let key = if self.normalize_key { raw_key.trim().to_lowercase() } else { raw_key };
            if key.is_empty() {
                continue;
            }
            if let Some(ms) = round_ms(&value, LIMIT_MS as f64).filter(|ms| *ms != 0) {
                out.push((key, ms));
            }
        }
        Ok(out)
    }
}

pub fn parse_offsets(text: &str, normalize_key: bool) -> Option<Vec<(String, i64)>> {
    let text = text.trim_start_matches('\u{feff}');
    let mut de = serde_json::Deserializer::from_str(text);
    let parsed = OrderedOffsets { normalize_key }.deserialize(&mut de).ok()?;
    de.end().ok()?;
    Some(parsed)
}

fn source_name(name: Option<&str>) -> &'static str {
    match name {
        Some("kugou") => "kugou",
        Some("netease") => "netease",
        Some("qq") => "qq",
        Some("apple-music") => "apple-music",
        _ => "lrclib",
    }
}

pub fn convert_cache(file_name: &str, text: &str, now_ms: u64) -> Option<(String, Option<Hit>, u64)> {
    let entry: OldCacheEntry = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if entry.key.is_empty() || entry.matcher_version < OLD_MATCHER_VERSION {
        return None;
    }
    if file_name != format!("{:016x}.json", stable_hash(&entry.key)) {
        return None;
    }
    let fetched_at_ms = entry.fetched_at.saturating_mul(1_000);
    match entry.lrc {
        Some(raw_lrc) => {
            if entry.source.as_deref() == Some("kugou") && !entry.word_times {
                return None;
            }
            if entry.source.as_deref() == Some("apple-music") && !entry.key.contains(APPLE_KEY) {
                return None;
            }
            let lines = lrc::read(&raw_lrc, entry.translation.as_deref().unwrap_or_default())?;
            if entry.key.ends_with(CHINESE_KEY) && !entry.words_first && !lines.has_words() {
                return None;
            }
            let hit = Hit { source: source_name(entry.source.as_deref()).to_owned(), lines };
            Some((entry.key, Some(hit), fetched_at_ms))
        }
        None => {
            if (0..MISSING_MS).contains(&now_ms.wrapping_sub(fetched_at_ms)) {
                Some((entry.key, None, fetched_at_ms))
            } else {
                None
            }
        }
    }
}

enum ReadOutcome {
    Text(String),
    Skip,
}

async fn read_file(fs: &dyn Fs, path: &str) -> Result<ReadOutcome, Failure> {
    let mut text = Text::default();
    loop {
        let request = Read { path: path.to_owned(), offset: text.read(), length: Some(PIECE), blob: false };
        match fs.read(Caller::default(), request).await {
            Ok(Contents { content: Content::Bytes(Bytes(more)), size }) => {
                if size > MAX_FILE_BYTES || text.read() + more.len() as u64 > MAX_FILE_BYTES {
                    return Ok(ReadOutcome::Skip);
                }
                match text.add(&more, size) {
                    Some(true) => return Ok(ReadOutcome::Text(text.done())),
                    Some(false) => {}
                    None => return Ok(ReadOutcome::Skip),
                }
            }
            Ok(Contents { content: Content::Text(whole), size }) => {
                if size > MAX_FILE_BYTES || whole.len() as u64 > MAX_FILE_BYTES {
                    return Ok(ReadOutcome::Skip);
                }
                return Ok(ReadOutcome::Text(whole));
            }
            Ok(_) => return Ok(ReadOutcome::Skip),
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => return Ok(ReadOutcome::Skip),
            Err(failure) => return Err(failure),
        }
    }
}

async fn write_text(fs: &dyn Fs, path: String, text: String) -> Result<(), Failure> {
    let bytes = text.into_bytes();
    let chunk_size = PIECE as usize;
    let mut chunks = bytes.chunks(chunk_size);
    let first = chunks.next().unwrap_or_default().to_vec();
    fs.write(Caller::default(), Put { path: path.clone(), content: Content::Bytes(Bytes(first)) }).await?;
    for more in chunks {
        fs.append(Caller::default(), Put { path: path.clone(), content: Content::Bytes(Bytes(more.to_vec())) }).await?;
    }
    Ok(())
}

async fn list_json(fs: &dyn Fs, folder: &str) -> Result<Vec<Entry>, Failure> {
    match fs.list(Caller::default(), At { path: folder.to_owned() }).await {
        Ok(listing) => Ok(listing
            .entries
            .into_iter()
            .filter(|entry| matches!(entry.kind, Kind::File | Kind::Link) && entry.name.ends_with(".json"))
            .collect()),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(Vec::new()),
        Err(failure) => Err(failure),
    }
}

async fn fetch_meta(legacy: Arc<dyn Legacy>, state: State) -> Meta {
    let mut meta = Meta::default();
    let home = match legacy.home(Caller::default(), ()).await {
        Ok(home) => home.path.as_deref().and_then(clean_home),
        Err(failure) => {
            eprintln!("the old home was not told: {}", failure.code);
            return meta;
        }
    };
    let Some(home) = home else {
        return meta;
    };
    meta.home = Some(home);
    if !state.settings {
        let wanted = Wanted { keys: KEYS.iter().map(|key| (*key).to_owned()).collect() };
        match legacy.settings(Caller::default(), wanted).await {
            Ok(settings) if settings.complete => {
                let mut adopt_ok = true;
                if let Some(raw) = settings.values.get(SETTINGS_KEY) {
                    match serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')).ok().filter(Value::is_object) {
                        Some(parsed) => {
                            let choices = carried(&parsed);
                            if !choices.is_empty()
                                && let Err(failure) = legacy.adopt_settings(Caller::default(), choices).await
                            {
                                eprintln!("the old lyrics settings were not carried over: {}", failure.code);
                                adopt_ok = false;
                            }
                        }
                        None => eprintln!("the old lyrics settings could not be read: invalid"),
                    }
                }
                if adopt_ok {
                    if let Some(raw) = settings.values.get(SONG_OFFSETS_KEY) {
                        match parse_offsets(raw, false) {
                            Some(songs) => meta.songs = songs,
                            None => eprintln!("the old song offsets could not be read: invalid"),
                        }
                    }
                    if let Some(raw) = settings.values.get(SOURCE_OFFSETS_KEY) {
                        match parse_offsets(raw, true) {
                            Some(players) => meta.players = players,
                            None => eprintln!("the old player offsets could not be read: invalid"),
                        }
                    }
                    meta.settings_done = true;
                }
            }
            Ok(_) => {}
            Err(failure) => eprintln!("the old lyrics settings could not be read: {}", failure.code),
        }
    }
    if !state.secret {
        match legacy.adopt_secrets(Caller::default(), ()).await {
            Ok(moved) => {
                meta.secret_done = true;
                meta.secret_moved = !moved.is_empty();
            }
            Err(failure) => eprintln!("the old apple music token could not be moved: {}", failure.code),
        }
    }
    meta
}

async fn migrate_cache(home: String, fs: Arc<dyn Fs>, timer: Arc<dyn Timer>, now_ms: u64) -> Cache {
    let old_dir = inside(&home, cache::FOLDER);
    let mut old_entries = match list_json(&*fs, &old_dir).await {
        Ok(entries) => entries,
        Err(failure) => {
            eprintln!("the old lyrics cache could not be listed: {}", failure.code);
            return Cache::default();
        }
    };
    if old_entries.is_empty() {
        return Cache { done: true, brought: 0 };
    }
    let mut existing: BTreeSet<String> = match list_json(&*fs, cache::FOLDER).await {
        Ok(entries) => entries.into_iter().map(|entry| entry.name).collect(),
        Err(failure) => {
            eprintln!("the lyrics cache could not be listed: {}", failure.code);
            return Cache::default();
        }
    };
    old_entries.sort_by(|a, b| Reverse((a.modified_ms, &a.name)).cmp(&Reverse((b.modified_ms, &b.name))));
    let mut pace = Pace::new(timer);
    let mut brought = 0_usize;
    let mut skipped = 0_usize;
    let mut failed_reads = 0_usize;
    let mut created = false;
    for entry in old_entries {
        if existing.len() + failed_reads >= MAX_KEPT {
            break;
        }
        if existing.contains(&entry.name) {
            pace.spend(entry.name.len().max(64)).await;
            continue;
        }
        let path = inside(&old_dir, &entry.name);
        let text = match read_file(&*fs, &path).await {
            Ok(ReadOutcome::Text(text)) => text,
            Ok(ReadOutcome::Skip) => {
                skipped += 1;
                pace.spend(MIN_PACE_BYTES).await;
                continue;
            }
            Err(failure) => {
                if failed_reads == 0 {
                    eprintln!("an old lyrics cache file could not be read: {}", failure.code);
                }
                failed_reads += 1;
                pace.spend(MIN_PACE_BYTES).await;
                continue;
            }
        };
        let bytes_read = text.len();
        let Some((key, found, fetched_at_ms)) = convert_cache(&entry.name, &text, now_ms) else {
            skipped += 1;
            pace.spend(bytes_read.max(MIN_PACE_BYTES)).await;
            continue;
        };
        let encoded = match cache::encode(&key, found, fetched_at_ms) {
            Ok(encoded) if encoded.len() as u64 <= MAX_FILE_BYTES => encoded,
            _ => {
                skipped += 1;
                pace.spend(bytes_read.max(MIN_PACE_BYTES)).await;
                continue;
            }
        };
        if !created {
            if let Err(failure) = fs.create_dir(Caller::default(), At { path: cache::FOLDER.to_owned() }).await {
                eprintln!("the lyrics cache folder could not be created: {}", failure.code);
                return Cache { done: false, brought };
            }
            created = true;
        }
        if let Err(failure) = write_text(&*fs, cache::path(&key), encoded).await {
            eprintln!("a migrated lyrics cache file could not be kept: {}", failure.code);
            return Cache { done: false, brought };
        }
        existing.insert(entry.name);
        brought += 1;
        pace.spend(bytes_read.max(MIN_PACE_BYTES)).await;
    }
    let mut io_failed = failed_reads > 0;
    if brought > 0
        && let Err(failure) = cache::trim(&*fs).await
    {
        eprintln!("the lyrics cache could not be trimmed: {}", failure.code);
        io_failed = true;
    }
    if skipped > 0 {
        eprintln!("skipped {skipped} old lyrics cache files");
    }
    Cache { done: !io_failed, brought }
}

async fn resume_cache(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>, timer: Arc<dyn Timer>, now_ms: u64) -> Cache {
    let home = match legacy.home(Caller::default(), ()).await {
        Ok(home) => home.path.as_deref().and_then(clean_home),
        Err(failure) => {
            eprintln!("the old home was not told: {}", failure.code);
            return Cache::default();
        }
    };
    match home {
        Some(home) => migrate_cache(home, fs, timer, now_ms).await,
        None => Cache::default(),
    }
}

impl Lyrics {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if self.old.done() {
            return;
        }
        if !self.old.settings || !self.old.secret {
            cx.run(fetch_meta(cx.service::<LegacyCalls>(), self.old), Act::OldMeta);
        } else if !self.old.cache {
            let work = resume_cache(cx.service::<LegacyCalls>(), cx.service::<FileCalls>(), cx.service::<TimerV1>(), cx.now_ms());
            cx.run(work, Act::OldCache);
        }
    }

    pub(crate) fn old_meta(&mut self, meta: Meta, cx: &mut Cx<Act>) {
        let mut changed_offsets = false;
        if meta.settings_done && !self.old.settings {
            if !meta.songs.is_empty() {
                self.songs.merge_old(meta.songs, MAX_SONGS);
                changed_offsets = true;
            }
            if !meta.players.is_empty() {
                self.players.merge_old(meta.players, MAX_PLAYERS);
                changed_offsets = true;
            }
            self.old.settings = true;
        }
        if meta.secret_done && !self.old.secret {
            self.old.secret = true;
            if meta.secret_moved {
                Self::list_tokens(cx);
            }
        }
        if changed_offsets {
            self.show_line(cx);
        }
        if !self.old.cache
            && let Some(home) = meta.home
        {
            let work = migrate_cache(home, cx.service::<FileCalls>(), cx.service::<TimerV1>(), cx.now_ms());
            cx.run(work, Act::OldCache);
        }
    }

    pub(crate) fn old_cache(&mut self, done: Cache, cx: &mut Cx<Act>) {
        if done.done {
            self.old.cache = true;
        }
        if done.done && done.brought > 0 {
            cx.start_afresh(true);
        }
    }
}
