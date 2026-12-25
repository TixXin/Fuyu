use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Entry, Put, Remove};
use serde::{Deserialize, Serialize};

use crate::disk::{files, inside, read};
use crate::found::Found;
use crate::matching::stable_hash;
use crate::uses::Fs;

pub const FOLDER: &str = "lyrics-cache";
pub const MISSING_MS: u64 = 24 * 60 * 60 * 1000;
pub const MAX_KEPT: usize = 2_000;

const VERSION: u32 = 1;
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub source: String,
    pub lines: Found,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    version: u32,
    key: String,
    fetched_at_ms: u64,
    found: Option<Hit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Known {
    Nothing,
    Missing,
    Found(Hit),
}

pub fn path(key: &str) -> String {
    inside(FOLDER, &format!("{:016x}.json", stable_hash(key)))
}

pub async fn get(fs: &dyn Fs, key: &str, now_ms: u64) -> Known {
    let kept = read(fs, path(key), MAX_FILE_BYTES).await;
    let kept = kept.and_then(|bytes| serde_json::from_str::<Kept>(std::str::from_utf8(&bytes).ok()?).ok());
    match kept.filter(|kept| kept.key == key && kept.version == VERSION) {
        Some(Kept { found: Some(hit), .. }) => match hit.lines.fitted() {
            Some(lines) => Known::Found(Hit { source: hit.source, lines }),
            None => Known::Nothing,
        },
        Some(kept) if (0..MISSING_MS).contains(&now_ms.wrapping_sub(kept.fetched_at_ms)) => Known::Missing,
        _ => Known::Nothing,
    }
}

pub fn oldest(mut entries: Vec<Entry>, keep: usize) -> Vec<String> {
    let mut names = Vec::new();
    while entries.len() > keep {
        let oldest = (0..entries.len()).min_by_key(|at| (entries[*at].modified_ms, &entries[*at].name));
        names.extend(oldest.map(|at| entries.swap_remove(at).name));
    }
    names
}

pub fn encode(key: &str, found: Option<Hit>, fetched_at_ms: u64) -> Result<String, Failure> {
    let kept = Kept { version: VERSION, key: key.to_owned(), fetched_at_ms, found };
    serde_json::to_string(&kept).map_err(|error| Failure::new("failed", error.to_string()))
}

pub async fn trim(fs: &dyn Fs) -> Result<(), Failure> {
    for name in oldest(files(fs, FOLDER).await, MAX_KEPT) {
        fs.remove(Caller::default(), Remove { path: inside(FOLDER, &name), recursive: false, permanent: true }).await?;
    }
    Ok(())
}

pub async fn put(fs: &dyn Fs, key: &str, found: Option<Hit>, now_ms: u64) -> Result<(), Failure> {
    let text = encode(key, found, now_ms)?;
    fs.create_dir(Caller::default(), At { path: FOLDER.to_owned() }).await?;
    fs.write(Caller::default(), Put { path: path(key), content: Content::Text(text) }).await?;
    trim(fs).await
}
