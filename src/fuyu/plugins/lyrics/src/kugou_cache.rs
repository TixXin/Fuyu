use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{Entry, KnownDirs};

use crate::disk::{files, inside, name_parts, read, slashed};
use crate::encoding::{marked, unmarked_wide};
use crate::format::krc;
use crate::found::Found;
use crate::simple::{Names, Simple};
use crate::uses::Fs;

const MAX_INI_BYTES: u64 = 64 * 1024;
const MAX_KRC_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TRIED: usize = 6;

pub fn folder_in_ini(bytes: &[u8]) -> Option<String> {
    let text = marked(bytes).or_else(|| unmarked_wide(bytes)).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned());
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        let value = value.trim().trim_matches('"');
        (key.trim().eq_ignore_ascii_case("LyricPath") && !value.is_empty()).then(|| slashed(value))
    })
}

pub fn name_in_file(stem: &str) -> Option<(&str, &str)> {
    let (artist, rest) = stem.split_once(" - ")?;
    let is_hex = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_hexdigit());
    let cut = rest.match_indices('-').map(|(at, _)| at).find(|&at| {
        let mut parts = rest[at + 1..].split('-');
        parts.next().is_some_and(|hash| hash.len() == 32 && is_hex(hash)) && parts.all(is_hex)
    })?;
    let title = rest[..cut].trim();
    (!title.is_empty()).then_some((title, artist.trim()))
}

pub fn words_in_file(text: &str, (title, artist, duration_ms): (&str, &str, i64), names: &Names) -> Option<Found> {
    let name = krc::header(text, "ti").filter(|name| !name.is_empty()).unwrap_or(title);
    let singer = krc::header(text, "ar").filter(|singer| !singer.is_empty()).unwrap_or(artist);
    let total = krc::header(text, "total").and_then(|total| total.parse().ok()).unwrap_or(0);
    names.is_same((title, artist, duration_ms), (name, singer, total)).then(|| krc::read(text, title)).flatten()
}

fn drive_of(home: &str) -> Option<&str> {
    home.split_once(":/").map(|(drive, _)| drive)
}

pub fn folders(known: &KnownDirs, ini: Option<&[u8]>) -> Vec<String> {
    let mut folders: Vec<String> = ini.and_then(folder_in_ini).into_iter().collect();
    if let Some(drive) = known.home.as_deref().and_then(drive_of) {
        let usual = format!("{drive}:/KuGou/Lyric");
        if !folders.iter().any(|folder| folder.eq_ignore_ascii_case(&usual)) {
            folders.push(usual);
        }
    }
    folders
}

async fn find_in(fs: &dyn Fs, simple: &Simple, folder: &str, playing: (&str, &str, i64)) -> Option<Found> {
    let entries = files(fs, folder).await;
    let is_wanted = |entry: &Entry, names: &Names| {
        let named = name_parts(&entry.name).filter(|(_, ending)| ending == "krc").and_then(|(stem, _)| name_in_file(stem));
        entry.size <= MAX_KRC_BYTES && named.is_some_and(|(name, singer)| names.is_same((playing.0, playing.1, 0), (name, singer, 0)))
    };
    let mut found: Vec<&Entry> = simple.settled(|names| entries.iter().filter(|entry| is_wanted(entry, names)).collect()).await;
    for _ in 0..MAX_TRIED {
        let Some(newest) = (0..found.len()).rev().max_by_key(|at| found[*at].modified_ms) else { break };
        let entry = found.swap_remove(newest);
        let bytes = read(fs, inside(folder, &entry.name), MAX_KRC_BYTES).await;
        let Some(text) = bytes.and_then(|bytes| krc::decrypt(&bytes)) else { continue };
        simple.rest(text.len()).await;
        let words = simple.settled(|names| words_in_file(&text, playing, names)).await;
        if words.is_some() {
            return words;
        }
    }
    None
}

pub async fn find(fs: &dyn Fs, simple: &Simple, playing: (&str, &str, i64)) -> Option<Found> {
    let known = fs.known_dirs(Caller::default(), ()).await.ok()?;
    let ini = match &known.config {
        Some(config) => read(fs, inside(config, "KuGou8/KuGou.ini"), MAX_INI_BYTES).await,
        None => None,
    };
    for folder in folders(&known, ini.as_deref()) {
        if let Some(found) = find_in(fs, simple, &folder, playing).await {
            return Some(found);
        }
    }
    None
}
