use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use super::{GONE, Snapshot, blocking, described};
use crate::{News, Status, files, lock, shared::Shared};

#[derive(Serialize, Deserialize)]
pub(super) struct Record {
    #[serde(flatten)]
    pub about: Snapshot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_digest: Option<String>,
    #[serde(default)]
    parts: Option<[bool; 2]>,
    #[serde(default)]
    pub positions: BTreeMap<String, usize>,
}

struct Part {
    live: PathBuf,
    ready: Option<PathBuf>,
    previous: PathBuf,
    saved: bool,
    installed: bool,
}

impl Part {
    fn prepare(
        live: PathBuf,
        source: &Path,
        work: &Path,
        expected: Option<bool>,
    ) -> io::Result<Self> {
        let ready = work.join(files::unused_name());
        let present = source.try_exists()?;
        if expected.is_some_and(|expected| expected != present) {
            return Err(io::Error::other("the snapshot is incomplete"));
        }
        if present {
            files::copy_tree(source, &ready, &|_| false)?;
        }
        Ok(Self {
            live,
            ready: present.then_some(ready),
            previous: work.join(files::unused_name()),
            saved: false,
            installed: false,
        })
    }

    fn replace(&mut self) -> io::Result<()> {
        if self.live.try_exists()? {
            files::rename(&self.live, &self.previous)?;
            self.saved = true;
        }
        if let Some(ready) = &self.ready {
            files::rename(ready, &self.live)?;
            self.installed = true;
        }
        Ok(())
    }

    fn undo(&self) -> io::Result<()> {
        if self.installed && let Some(ready) = &self.ready {
            files::rename(&self.live, ready)?;
        }
        if self.saved {
            files::rename(&self.previous, &self.live)?;
        }
        Ok(())
    }
}

impl Shared {
    pub(super) async fn copy_data(&self, id: &Arc<str>) -> Result<Record, String> {
        self.close_files(id).await?;
        let kept = self.kept(id, "");
        self.store.flush_for(&kept).await?;
        let (entry, package, positions) = {
            let book = lock(&self.book);
            (
                book.roster.plugins.get(&**id).cloned(),
                book.packages.get(id).cloned(),
                book.roster.positions(id),
            )
        };
        let entry = entry.ok_or_else(|| format!("{id} is not installed"))?;
        let about = Snapshot {
            runtime: entry.runtime,
            name: files::unused_name(),
            source: Some(entry.source()),
            version: entry.version,
            folder: entry.folder,
            at: files::now_ms(),
        };
        let folder = self.snapshots(id).join(&about.name);
        let data = self.data(id);
        let shared = self.arc().ok_or(GONE)?;
        blocking(move || {
            let copy = || -> io::Result<Record> {
                let skip = |inner: &Path| {
                    package.as_ref().is_some_and(|package| package.is_cache(inner))
                };
                let has_data = data.try_exists()?;
                if has_data {
                    files::copy_tree(&data, &folder.join("data"), &skip)?;
                }
                let _settings = lock(&shared.setting);
                let has_kept = kept.try_exists()?;
                if has_kept {
                    files::copy_tree(&kept, &folder.join("kept"), &|_| false)?;
                }
                let record = Record {
                    about,
                    market_digest: entry.market_digest,
                    parts: Some([has_data, has_kept]),
                    positions,
                };
                files::write(&folder.join("snapshot.json"), &serde_json::to_vec(&record)?)?;
                Ok(record)
            };
            copy().map_err(|error| {
                let _ = fs::remove_dir_all(&folder);
                described(error)
            })
        })
        .await
    }

    pub(super) async fn restore(&self, id: &Arc<str>, record: &Record) -> Result<(), String> {
        self.close_files(id).await?;
        let from = self.snapshots(id).join(&record.about.name);
        let work = self.trash().join(files::unused_name());
        let data = self.data(id);
        let kept = self.kept(id, "");
        let expected = record.parts;
        let shared = self.arc().ok_or(GONE)?;
        let staged = work.clone();
        let prepared = blocking(move || {
            let prepare = || -> io::Result<[Part; 2]> {
                fs::create_dir_all(&staged)?;
                Ok([
                    Part::prepare(data, &from.join("data"), &staged, expected.map(|p| p[0]))?,
                    Part::prepare(kept, &from.join("kept"), &staged, expected.map(|p| p[1]))?,
                ])
            };
            prepare().map_err(|error| {
                let _ = fs::remove_dir_all(&staged);
                described(error)
            })
        })
        .await?;
        self.store.forget(&self.kept(id, "")).await;
        blocking(move || {
            let mut parts = prepared;
            let settings = lock(&shared.setting);
            let result = parts.iter_mut().try_for_each(Part::replace);
            if result.is_err() {
                let mut failed = None;
                for part in parts.iter().rev() {
                    if let Err(error) = part.undo() {
                        failed = Some(error);
                    }
                }
                if let Some(error) = failed {
                    return Err(format!("the previous folders could not be put back: {error}"));
                }
            }
            drop(settings);
            let _ = fs::remove_dir_all(work);
            result.map_err(described)
        })
        .await
    }

    pub(super) fn record(&self, id: &str, name: &str) -> Result<Record, String> {
        if Path::new(name).file_name() != Some(std::ffi::OsStr::new(name)) {
            return Err("that copy is not there any more".into());
        }
        let folder = self.snapshots(id).join(name);
        let bytes = fs::read(folder.join("snapshot.json")).map_err(described)?;
        let record: Record = serde_json::from_slice(&bytes).map_err(described)?;
        if record.about.name != name {
            return Err("the snapshot does not match its folder".into());
        }
        Ok(record)
    }

    pub(super) fn blocked(&self, id: &Arc<str>, why: String) {
        let status = Status::Broken { why: why.clone() };
        let unit = self.unit(id);
        {
            let mut book = lock(&self.book);
            book.roster.paused.insert(id.to_string());
            book.roster.suspended.remove(&**id);
            book.packages.remove(id);
            if let Some(unit) = unit {
                lock(&unit.status).clone_from(&status);
            }
        }
        self.tell(News::Status { plugin: Arc::clone(id), status });
        self.trouble(Some(id), why);
        self.holder_changed();
    }

    async fn recover(&self, id: &Arc<str>, name: &str) -> Result<(), String> {
        let record = self.record(id, name)?;
        let before = &record.about;
        let package = self.snapshot_package(id, before)?;
        self.restore(id, &record).await?;
        lock(&self.book)
            .roster
            .change(|roster| {
                if let Some(entry) = roster.plugins.get_mut(&**id) {
                    entry.runtime = before.runtime;
                    entry.version.clone_from(&before.version);
                    entry.folder.clone_from(&before.folder);
                    entry.comes_from(before.source.clone());
                    entry.market_digest.clone_from(&record.market_digest);
                    entry.updating = None;
                }
                self.sync_holders(roster, &package, Some(&record));
            })
            .map_err(described)
    }

    pub async fn finish_interrupted(&self) {
        let interrupted: Vec<(Arc<str>, String)> = {
            let book = lock(&self.book);
            book.roster
                .plugins
                .iter()
                .filter_map(|(id, entry)| Some((Arc::from(id.as_str()), entry.updating.clone()?)))
                .collect()
        };
        for (id, name) in interrupted {
            match self.recover(&id, &name).await {
                Ok(()) => self.trouble(
                    Some(&id),
                    "an update was cut off, so the version before it is back",
                ),
                Err(error) => self.blocked(
                    &id,
                    format!("an update was cut off, and its data could not be put back: {error}"),
                ),
            }
        }
    }
}
