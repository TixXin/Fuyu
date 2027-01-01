use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::{
    Market, Stuck,
    fetch::{Wanted, part_of},
    index::{Hosts, is_address, is_hex},
    sign::sha256,
};

const MOST: usize = 3;
const FILE_MOST: u64 = 1536 << 10;
const SIDE_MOST: u32 = 8192;
const PIXELS_MOST: u64 = 16 << 20;
const KEPT_MOST: u64 = 24 << 20;
const LEFT_BEHIND: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Picture {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    fn is_sound(&self, hosts: Hosts) -> bool {
        let pixels = u64::from(self.width) * u64::from(self.height);
        is_address(&self.url, hosts)
            && is_hex(&self.sha256, 64)
            && (1..=FILE_MOST).contains(&self.size)
            && self.width.max(self.height) <= SIDE_MOST
            && (1..=PIXELS_MOST).contains(&pixels)
    }
}

pub(super) fn listed<'de, D: Deserializer<'de>>(given: D) -> Result<Vec<Picture>, D::Error> {
    let Value::Array(all) = Value::deserialize(given)? else { return Ok(Vec::new()) };
    Ok(all.into_iter().filter_map(|one| serde_json::from_value(one).ok()).collect())
}

pub(super) fn usable(pictures: &mut Vec<Picture>, hosts: Hosts) {
    pictures.retain(|picture| picture.is_sound(hosts));
    pictures.truncate(MOST);
}

fn is_it(bytes: &[u8], picture: &Picture) -> bool {
    bytes.len() as u64 == picture.size && sha256(bytes) == picture.sha256
}

fn kept(place: &Path, picture: &Picture) -> Option<Vec<u8>> {
    if fs::metadata(place).ok()?.len() != picture.size {
        return None;
    }
    let bytes = fs::read(place).ok().filter(|bytes| is_it(bytes, picture))?;
    let _ = fs::File::options().write(true).open(place).and_then(|file| file.set_modified(SystemTime::now()));
    Some(bytes)
}

fn trim(folder: &Path, most: u64) {
    let Ok(found) = fs::read_dir(folder) else { return };
    let mut files = Vec::new();
    for entry in found.flatten() {
        let Ok(about) = entry.metadata() else { continue };
        let changed = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if about.is_file() {
            files.push((changed, about.len(), entry.path()));
        } else if changed.elapsed().is_ok_and(|age| age > LEFT_BEHIND) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    files.sort_by_key(|file| std::cmp::Reverse(file.0));
    let mut total = 0;
    for (_, size, place) in files {
        total += size;
        if total > most {
            let _ = fs::remove_file(place);
        }
    }
}

async fn off<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, Stuck> {
    tokio::task::spawn_blocking(work).await.map_err(|error| Stuck::Disk(error.to_string()))
}

impl Market {
    fn listed_picture(&self, id: &str, sha256: &str) -> Option<Picture> {
        let index = self.now().index.clone()?;
        let releases = &index.get(id)?.releases;
        releases.iter().flat_map(|release| &release.pictures).find(|picture| picture.sha256 == sha256).cloned()
    }

    pub async fn picture(&self, id: &str, sha256: &str) -> Result<Vec<u8>, Stuck> {
        let picture = self.listed_picture(id, sha256).ok_or(Stuck::NothingNewer)?;
        let folder = self.kept.pictures();
        let place = folder.join(&picture.sha256);
        let _turn = self.pictures.acquire().await.map_err(|_| Stuck::Busy)?;
        let (at, one) = (place.clone(), picture.clone());
        if let Some(bytes) = off(move || kept(&at, &one)).await? {
            return Ok(bytes);
        }
        let beside = folder.clone();
        let fresh = off(move || fs::create_dir_all(&beside).and_then(|()| tempfile::tempdir_in(&beside))).await?;
        let fresh = fresh.map_err(|error| Stuck::Disk(error.to_string()))?;
        let wanted = Wanted { url: &picture.url, sha256: &picture.sha256, size: picture.size };
        let bytes = self.fetcher.package(wanted, fresh.path(), std::sync::Arc::new(|_| {})).await?;
        let part = part_of(fresh.path(), &picture.sha256);
        off(move || {
            if let Err(why) = fs::rename(part, &place) {
                log::warn!("the market: a picture was not kept: {why}");
            }
            drop(fresh);
            trim(&folder, KEPT_MOST);
        })
        .await?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests;
