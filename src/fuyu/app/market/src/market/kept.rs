use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use app_kernel::{Preferences, reach_disk};
use serde::{Deserialize, Serialize};

use super::{BatchItem, author::Pin, fetch::PART, revoked::Revoked};

pub const FOLDER: &str = "market";
const STATE: &str = "state.json";
const DOWNLOADS: &str = "downloads";
const PICTURES: &str = "pictures";
const SIGNATURE: &str = "sig";
const SEEN: &str = "seen";
const REVOKED: &str = "revoked";
const PLUGINS: &str = "plugins";
const CHOSEN: &str = "chosen";
const PENDING: &str = "pending";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Seen {
    pub serial: u64,
    pub at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Known {
    #[serde(flatten)]
    pub pin: Pin,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub installed_once: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off_before_revoked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

impl Known {
    pub fn was_here(&self) -> bool {
        self.installed_once || !self.pin.repository.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Chosen {
    pub by_itself: bool,
    pub beta: BTreeSet<String>,
}

impl Default for Chosen {
    fn default() -> Self {
        Self { by_itself: true, beta: BTreeSet::new() }
    }
}

pub struct Kept {
    folder: PathBuf,
    state: Preferences,
}

fn put(place: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let fresh = place.with_extension("new");
    let mut file = fs::File::create(&fresh)?;
    file.write_all(bytes)?;
    reach_disk(&file)?;
    drop(file);
    fs::rename(fresh, place)
}

impl Kept {
    pub fn open(data: &Path) -> (Self, Option<String>) {
        let folder = data.join(FOLDER);
        let (state, trouble) = Preferences::open(folder.join(STATE));
        (Self { folder, state }, trouble)
    }

    pub fn downloads(&self) -> PathBuf {
        self.folder.join(DOWNLOADS)
    }

    pub fn pictures(&self) -> PathBuf {
        self.folder.join(PICTURES)
    }

    pub fn sealed(&self, name: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        let place = self.folder.join(name);
        let signature = self.folder.join(format!("{name}.{SIGNATURE}"));
        Some((fs::read(place).ok()?, fs::read(signature).ok()?))
    }

    pub fn keep_sealed(&self, name: &str, text: &[u8], signature: &[u8]) -> Result<(), String> {
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(&self.folder)?;
            put(&self.folder.join(name), text)?;
            put(&self.folder.join(format!("{name}.{SIGNATURE}")), signature)
        };
        write().map_err(|error| error.to_string())
    }

    pub fn seen(&self) -> Seen {
        self.state.read(SEEN).0
    }

    pub fn see(&self, seen: &Seen) -> Result<(), String> {
        self.state.set(SEEN, seen)
    }

    pub fn revoked(&self) -> Revoked {
        self.state.read(REVOKED).0
    }

    pub fn revoke(&self, revoked: &Revoked) -> Result<(), String> {
        self.state.set(REVOKED, revoked)
    }

    pub fn known(&self) -> BTreeMap<String, Known> {
        self.state.get(PLUGINS).ok().flatten().unwrap_or_default()
    }

    pub fn know(&self, known: &BTreeMap<String, Known>) -> Result<(), String> {
        self.state.set(PLUGINS, known)
    }

    pub fn chosen(&self) -> Chosen {
        self.state.read(CHOSEN).0
    }

    pub fn choose(&self, chosen: &Chosen) -> Result<(), String> {
        self.state.set(CHOSEN, chosen)
    }

    pub fn pending(&self) -> Result<Vec<BatchItem>, String> {
        Ok(self.state.get(PENDING)?.unwrap_or_default())
    }

    pub fn save_pending(&self, items: &[BatchItem]) -> Result<(), String> {
        self.state.set(PENDING, &items)
    }

    pub fn drop_parts(&self, still_listed: impl Fn(&str) -> bool) {
        let Ok(found) = fs::read_dir(self.downloads()) else { return };
        for file in found.flatten().map(|entry| entry.path()) {
            let is_part = file.extension().is_some_and(|ending| ending == PART);
            let name = file.file_stem().and_then(|name| name.to_str());
            if is_part && !name.is_some_and(&still_listed) {
                let _ = fs::remove_file(file);
            }
        }
    }
}
