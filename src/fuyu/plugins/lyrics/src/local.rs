use fuyu_system_data::fs::Fs;

use crate::disk::{files, inside, name_parts, read, slashed};
use crate::encoding::decode;
use crate::format::{lrc, ttml};
use crate::found::Found;
use crate::matching::{clean_title, fold, same_artist, variant_conflict};

pub const MAX_FILE_BYTES: u64 = 512 * 1024;

const BY_TITLE: u8 = 1;
const BY_BOTH: u8 = 2;

pub fn stem_score(stem: &str, title: &str, artist: &str) -> u8 {
    let wanted = clean_title(title);
    if wanted.is_empty() {
        return 0;
    }
    let stem = fold(stem);
    let named = |part: &str| clean_title(part) == wanted && !variant_conflict(title, part);
    let sung = |part: &str| !artist.is_empty() && same_artist(part, artist);
    if stem.split_once(" - ").is_some_and(|(left, right)| (named(right) && sung(left)) || (named(left) && sung(right))) {
        return BY_BOTH;
    }
    if named(&stem) { BY_TITLE } else { 0 }
}

struct Candidate {
    score: u8,
    stem: String,
    is_ttml: bool,
    name: String,
}

pub async fn find(fs: &dyn Fs, folder: &str, title: &str, artist: &str) -> Option<Found> {
    let folder = slashed(folder);
    let mut candidates: Vec<Candidate> = Vec::new();
    for entry in files(fs, &folder).await {
        let Some((stem, ending)) = name_parts(&entry.name) else { continue };
        if !matches!(ending.as_str(), "lrc" | "ttml") || entry.size > MAX_FILE_BYTES {
            continue;
        }
        let score = stem_score(stem, title, artist);
        if score > 0 {
            candidates.push(Candidate { score, stem: stem.to_owned(), is_ttml: ending == "ttml", name: entry.name.clone() });
        }
    }
    let best = candidates.iter().map(|candidate| candidate.score).max()?;
    candidates.retain(|candidate| candidate.score == best);
    if best == BY_TITLE && candidates.iter().any(|candidate| candidate.stem != candidates[0].stem) {
        return None;
    }
    while let Some(first) = (0..candidates.len()).min_by_key(|at| (&candidates[*at].stem, !candidates[*at].is_ttml)) {
        let candidate = candidates.swap_remove(first);
        let Some(bytes) = read(fs, inside(&folder, &candidate.name), MAX_FILE_BYTES).await else { continue };
        let text = decode(&bytes);
        let found = if candidate.is_ttml { ttml::read(&text) } else { lrc::read(&text, "") };
        if found.is_some() {
            return found;
        }
    }
    None
}
