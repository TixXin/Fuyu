use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use tokio::sync::oneshot;

use crate::{
    chosen::hooks_of,
    files,
    ledger::Undo,
    lock,
    news::News,
    package::Package,
    roster::{Entry, Why},
    shared::{Shared, UnitHandle},
    source::Source,
    system::forget_all,
    unit::{Msg, Status, Unit},
    version::rank,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Patience {
    User,
    Background,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub runtime: fuyu_api::PluginRuntime,
    pub name: String,
    pub version: String,
    pub folder: String,
    pub at: u64,
    #[serde(default)]
    pub source: Option<Source>,
}

const GONE: &str = "Fuyu is closing";

fn described(error: impl std::fmt::Display) -> String {
    error.to_string()
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(described)?
}

impl Shared {
    fn arc(&self) -> Option<Arc<Self>> {
        self.me.upgrade()
    }

    pub fn unit(&self, id: &Arc<str>) -> Option<UnitHandle> {
        if let Some(unit) = lock(&self.book).units.get(id) {
            return Some(unit.clone());
        }
        let unit = Unit::spawn(Arc::clone(id), &self.arc()?);
        Some(
            lock(&self.book)
                .units
                .entry(Arc::clone(id))
                .or_insert(unit)
                .clone(),
        )
    }

    pub async fn ask_unit<T>(
        &self,
        id: &str,
        make: impl FnOnce(oneshot::Sender<T>) -> Msg,
    ) -> Result<T, String> {
        let (tx, rx) = oneshot::channel();
        let msg = make(tx);
        let stopping = matches!(msg, Msg::Off { .. } | Msg::Rest { .. });
        if !self.send(id, msg) {
            return Err(format!("{id} is not installed"));
        }
        let result = rx.await.map_err(|_| GONE.to_owned())?;
        if stopping {
            self.runner.wait_stopped(id).await;
        }
        Ok(result)
    }

    fn folder_of(&self, name: &str) -> PathBuf {
        self.packages().join(name)
    }

    pub fn read_again(&self, id: &Arc<str>) -> Result<(), String> {
        let folder = {
            let book = lock(&self.book);
            let unread = !book.packages.contains_key(id);
            let entry = book.roster.plugins.get(&**id).filter(|_| unread);
            entry.map(|entry| (self.folder_of(&entry.folder), entry.runtime))
        };
        let Some((folder, runtime)) = folder else {
            return Ok(());
        };
        let package = Package::installed(&folder, id, runtime)?;
        lock(&self.book)
            .packages
            .insert(Arc::clone(id), Arc::new(package));
        self.tell(News::Plugins);
        Ok(())
    }

    pub fn holder_changed(&self) {
        let services: Vec<String> = {
            let book = lock(&self.book);
            let all = book
                .packages
                .values()
                .flat_map(|package| package.manifest.provides.iter().cloned());
            all.collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        for service in services {
            let now = self.publisher(&service);
            let nudged = self
                .hub
                .provider_changed(&|name| name == service, now.as_deref());
            self.nudge(nudged);
        }
        self.listen_ahead();
        self.commands_changed();
    }

    pub fn commands_changed(&self) {
        let hear = lock(&self.systems).holders_changed();
        hear.iter().for_each(|hear| hear());
        self.tell(News::Commands);
    }

    async fn staged(&self, from: PathBuf) -> Result<(Package, PathBuf), String> {
        let packages = self.packages();
        blocking(move || {
            let found = Package::read(&from)?;
            if !found.runs_here() {
                return Err(format!("{} does not run on this system", found.id));
            }
            let name = format!(
                "{}/{}-{}",
                found.id,
                found.manifest.version,
                files::unused_name()
            );
            let folder = packages.join(&name);
            let staging = packages.join(".staging").join(files::unused_name());
            files::copy_tree(&from, &staging, &|_| false).map_err(described)?;
            files::rename(&staging, &folder).map_err(described)?;
            Ok((Package::read(&folder)?, PathBuf::from(name)))
        })
        .await
    }

    fn joined(roster: &mut crate::roster::Roster, package: &Package) {
        for service in &package.manifest.provides {
            roster.join(service, None, &package.id);
        }
        for agent in package.hooks() {
            roster.join(&hooks_of(agent), None, &package.id);
        }
        for entry in &package.manifest.points {
            if let Some(replaced) = &entry.replaces {
                let base = replaced.rsplit_once('/').map(|(base, _)| base.to_owned());
                let base = base.filter(|base| roster.plugins.contains_key(base));
                roster.join(replaced, base.as_deref(), &package.id);
            }
        }
    }

    pub async fn install(
        &self,
        from: PathBuf,
        source: Source,
        patience: Patience,
        off: Option<Why>,
    ) -> Result<Arc<str>, String> {
        let (package, name) = self.staged(from).await?;
        let id = Arc::clone(&package.id);
        if let Err(refusal) = source.may_bring(&id) {
            let _ = files::discard(&self.packages().join(&name), &self.trash());
            return Err(refusal);
        }
        let _one_at_a_time = self.unit(&id).ok_or(GONE)?.gate.lock_owned().await;
        let name = name.to_string_lossy().replace('\\', "/");
        let old = lock(&self.book).roster.plugins.get(&*id).map(|entry| entry.runtime);
        let result = match old {
            Some(runtime) if patience == Patience::Background && runtime != package.manifest.runtime =>
                Err("插件类型变了，请手动更新 / Update manually to change runtime".into()),
            Some(_) => self.update(Arc::new(package), name.clone(), source, patience).await,
            None => self.first(package, name.clone(), source, off),
        };
        if result.is_err() {
            let _ = files::discard(&self.folder_of(&name), &self.trash());
        }
        self.tell(News::Plugins);
        result.map(|()| id)
    }

    fn first(&self, package: Package, folder: String, source: Source, off: Option<Why>) -> Result<(), String> {
        let id = Arc::clone(&package.id);
        let mut entry = Entry {
            runtime: package.manifest.runtime,
            version: package.manifest.version.clone(),
            folder,
            official: false,
            market: false,
            developer: None,
            off: off.clone(),
            since: files::now_ms(),
            updating: None,
            extra: Default::default(),
        };
        entry.comes_from(Some(source));
        let mut book = lock(&self.book);
        let written = book.roster.change(|roster| {
            roster.plugins.insert(id.to_string(), entry);
            roster.paused.remove(&*id);
            roster.dismiss(&id);
            Self::joined(roster, &package);
        });
        written.map_err(described)?;
        book.packages.insert(Arc::clone(&id), Arc::new(package));
        drop(book);
        if off.is_none() {
            self.wake(&id);
        } else if let Some(unit) = self.unit(&id) {
            let status = Status::Off { why: off };
            lock(&unit.status).clone_from(&status);
            self.tell(News::Status { plugin: id, status });
        }
        Ok(())
    }

    async fn update(
        &self,
        new: Arc<Package>,
        folder: String,
        source: Source,
        patience: Patience,
    ) -> Result<(), String> {
        let id = Arc::clone(&new.id);
        let patience = (patience == Patience::User).then_some(self.limits.update_wait);
        let snapshot = self.pause_and_copy(&id, patience).await?;
        let state = snapshot.1;
        self.swap(
            &id,
            Target {
                package: new,
                folder,
                source: Some(source),
                restore: None,
                state,
            },
            &snapshot.0,
        )
        .await?;
        self.tidy_snapshots(&id);
        Ok(())
    }

    async fn pause_and_copy(
        &self,
        id: &Arc<str>,
        patience: Option<Duration>,
    ) -> Result<(Snapshot, Option<Box<RawValue>>), String> {
        let running = !matches!(
            self.status(id),
            None | Some(Status::Off { .. } | Status::NotNeeded | Status::Broken { .. })
        );
        let state = if running {
            self.ask_unit(id, |done| Msg::Rest { patience, done })
                .await?
        } else {
            self.saved_state(id)
        };
        let copied = self.copy_data(id).await;
        match copied {
            Ok(snapshot) => Ok((snapshot, state)),
            Err(error) => {
                if running {
                    self.back(id, state).await;
                }
                Err(format!(
                    "its data could not be copied first, so nothing was changed: {error}"
                ))
            }
        }
    }

    fn saved_state(&self, id: &str) -> Option<Box<RawValue>> {
        let bytes = self.store.read(&self.kept(id, "state.json")).ok()??;
        serde_json::from_slice(&bytes).ok()
    }

    async fn back(&self, id: &Arc<str>, state: Option<Box<RawValue>>) {
        let package = lock(&self.book).packages.get(id).cloned();
        if let Some(package) = package {
            let _ = self
                .ask_unit(id, |done| Msg::Back {
                    package,
                    state,
                    done,
                })
                .await;
        }
    }

    async fn copy_data(&self, id: &Arc<str>) -> Result<Snapshot, String> {
        self.close_files(id);
        self.store.flush().await;
        let (entry, package) = {
            let book = lock(&self.book);
            (
                book.roster.plugins.get(&**id).cloned(),
                book.packages.get(id).cloned(),
            )
        };
        let entry = entry.ok_or_else(|| format!("{id} is not installed"))?;
        let snapshot = Snapshot {
            runtime: entry.runtime,
            name: files::unused_name(),
            source: Some(entry.source()),
            version: entry.version,
            folder: entry.folder,
            at: files::now_ms(),
        };
        let folder = self.snapshots(id).join(&snapshot.name);
        let (data, kept, about) = (self.data(id), self.kept(id, ""), snapshot.clone());
        blocking(move || {
            let copy = || -> std::io::Result<()> {
                let skip = |inner: &Path| {
                    package
                        .as_ref()
                        .is_some_and(|package| package.is_cache(inner))
                };
                if data.is_dir() {
                    files::copy_tree(&data, &folder.join("data"), &skip)?;
                }
                if kept.is_dir() {
                    files::copy_tree(&kept, &folder.join("kept"), &|_| false)?;
                }
                files::write(&folder.join("snapshot.json"), &serde_json::to_vec(&about)?)
            };
            copy().map_err(|error| {
                let _ = std::fs::remove_dir_all(&folder);
                described(error)
            })
        })
        .await?;
        Ok(snapshot)
    }

    fn close_files(&self, id: &Arc<str>) {
        let failed = lock(&self.systems).close_files(id);
        for trouble in failed {
            self.trouble(Some(id), trouble);
        }
    }

    async fn restore(&self, id: &Arc<str>, name: &str) -> Result<(), String> {
        self.close_files(id);
        self.store.forget(&self.kept(id, "")).await;
        let (from, trash) = (self.snapshots(id).join(name), self.trash());
        let places = [("data", self.data(id)), ("kept", self.kept(id, ""))];
        blocking(move || {
            for (part, place) in places {
                let source = from.join(part);
                let ready = trash.join(files::unused_name());
                if source.is_dir() {
                    files::copy_tree(&source, &ready, &|_| false).map_err(described)?;
                }
                files::discard(&place, &trash).map_err(described)?;
                if ready.is_dir() {
                    files::rename(&ready, &place).map_err(described)?;
                }
            }
            Ok(())
        })
        .await
    }

    fn mark(&self, id: &str, snapshot: Option<&str>) -> Result<(), String> {
        let written = lock(&self.book).roster.change(|roster| {
            if let Some(entry) = roster.plugins.get_mut(id) {
                entry.updating = snapshot.map(str::to_owned);
            }
        });
        written.map_err(described)
    }

    async fn swap(&self, id: &Arc<str>, target: Target, before: &Snapshot) -> Result<(), String> {
        let old_state = self.saved_state(id);
        let status = self.status(id);
        let trying = matches!(status, Some(Status::Updating));
        if let Err(error) = self.mark(id, Some(&before.name)) {
            if trying {
                self.back(id, old_state).await;
            }
            let _ = files::discard(&self.snapshots(id).join(&before.name), &self.trash());
            return Err(format!("nothing was changed: {error}"));
        }
        let tried = async {
            if let Some(name) = &target.restore {
                self.restore(id, name).await?;
            }
            if trying {
                let state = if target.restore.is_some() {
                    self.saved_state(id)
                } else {
                    target.state.clone()
                };
                let package = Arc::clone(&target.package);
                let forgets = self.is_elsewhere(id, target.source.as_ref());
                self.ask_unit(id, |done| Msg::Try {
                    package,
                    state,
                    forgets,
                    done,
                })
                .await??;
            }
            self.commit(id, &target)
        }
        .await;
        match tried {
            Ok(old) => {
                if trying
                    && !self
                        .ask_unit(id, |done| Msg::Accept { done })
                        .await
                        .unwrap_or(false)
                {
                    if let Some(old) = old {
                        self.uncommit(id, old);
                    }
                    return Err(self
                        .give_up(
                            id,
                            before,
                            old_state,
                            trying,
                            "it stopped just after it was started".into(),
                        )
                        .await);
                }
                if let Err(error) = self.mark(id, None) {
                    self.trouble(
                        Some(id),
                        format!("the update could not be marked as finished: {error}"),
                    );
                }
                let forgiven = self.forgive(id);
                if (forgiven || matches!(status, Some(Status::NotNeeded | Status::Broken { .. })))
                    && lock(&self.book).roster.enabled(id)
                {
                    self.wake(id);
                }
                self.holder_changed();
                Ok(())
            }
            Err(error) => Err(self.give_up(id, before, old_state, trying, error).await),
        }
    }

    fn forgive(&self, id: &Arc<str>) -> bool {
        let faulty = |entry: &Entry| matches!(entry.off, Some(Why::Faults { .. }));
        let mut book = lock(&self.book);
        if !book.roster.plugins.get(&**id).is_some_and(faulty) {
            return false;
        }
        let written = book.roster.change(|roster| {
            if let Some(entry) = roster.plugins.get_mut(&**id) {
                entry.off = None;
            }
        });
        drop(book);
        if let Err(error) = &written {
            let error = format!("another version is there, but it could not be turned on: {error}");
            self.trouble(Some(id), error);
        }
        written.is_ok()
    }

    async fn give_up(
        &self,
        id: &Arc<str>,
        before: &Snapshot,
        state: Option<Box<RawValue>>,
        trying: bool,
        error: String,
    ) -> String {
        if trying {
            let _ = self
                .ask_unit(id, |done| Msg::Rest {
                    patience: Some(Duration::ZERO),
                    done,
                })
                .await;
        }
        let restored = self.restore(id, &before.name).await;
        if trying {
            self.back(id, state).await;
        }
        match restored {
            Ok(()) => {
                if let Err(error) = self.mark(id, None) {
                    self.trouble(Some(id), error);
                }
                let _ = files::discard(&self.snapshots(id).join(&before.name), &self.trash());
                format!("the new version did not work, so the old one is back: {error}")
            }
            Err(trouble) => format!(
                "the new version did not work ({error}), and its data could not be put back: {trouble}"
            ),
        }
    }

    fn commit(
        &self,
        id: &Arc<str>,
        target: &Target,
    ) -> Result<Option<Before>, String> {
        let mut book = lock(&self.book);
        let old = book.roster.plugins.get(&**id).cloned();
        let old = old.zip(book.packages.get(id).cloned());
        let written = book.roster.change(|roster| {
            let mut same = false;
            if let Some(entry) = roster.plugins.get_mut(&**id) {
                entry.runtime = target.package.manifest.runtime;
                entry.version.clone_from(&target.package.manifest.version);
                entry.folder.clone_from(&target.folder);
                same = entry.comes_from(target.source.clone());
            }
            Self::joined(roster, &target.package);
            !same && roster.lapse(id)
        });
        let dismissed = written.map_err(described)?;
        book.packages
            .insert(Arc::clone(id), Arc::clone(&target.package));
        Ok(old.map(|(entry, package)| Before {
            entry,
            package,
            dismissed,
        }))
    }

    fn uncommit(&self, id: &Arc<str>, old: Before) {
        let mut book = lock(&self.book);
        let again = old.dismissed && book.roster.deputy().is_none();
        let written = book.roster.change(|roster| {
            roster.plugins.insert(id.to_string(), old.entry);
            again && roster.choose_deputy(Some(id))
        });
        book.packages.insert(Arc::clone(id), old.package);
        drop(book);
        if let Err(error) = written {
            self.trouble(Some(id), described(error));
        }
    }

    pub fn list_snapshots(&self, id: &str) -> Vec<Snapshot> {
        let Ok(folders) = std::fs::read_dir(self.snapshots(id)) else {
            return Vec::new();
        };
        let mut all: Vec<Snapshot> = folders
            .flatten()
            .filter_map(|folder| {
                serde_json::from_slice(&std::fs::read(folder.path().join("snapshot.json")).ok()?)
                    .ok()
            })
            .collect();
        all.sort_by(|a, b| (b.at, &b.name).cmp(&(a.at, &a.name)));
        all
    }

    pub async fn go_back_to(&self, id: &Arc<str>, name: &str) -> Result<(), String> {
        let unit = self.unit(id).ok_or(GONE)?;
        let _one_at_a_time = unit.gate.lock_owned().await;
        let chosen = self
            .list_snapshots(id)
            .into_iter()
            .find(|snapshot| snapshot.name == name);
        let chosen = chosen.ok_or_else(|| "that copy is not there any more".to_owned())?;
        let package = Arc::new(Package::installed(&self.folder_of(&chosen.folder), id, chosen.runtime)?);
        let (before, state) = self
            .pause_and_copy(id, Some(self.limits.update_wait))
            .await?;
        let target = Target {
            package,
            folder: chosen.folder,
            source: chosen.source,
            restore: Some(chosen.name),
            state,
        };
        self.swap(id, target, &before).await?;
        self.tidy_snapshots(id);
        self.tell(News::Plugins);
        Ok(())
    }

    pub async fn go_before(&self, id: &Arc<str>) {
        let now = lock(&self.book)
            .roster
            .plugins
            .get(&**id)
            .map(|entry| entry.version.clone());
        let recent = files::now_ms().saturating_sub(self.limits.suspect_for.as_millis() as u64);
        let Some(now) = now.as_deref().and_then(rank) else {
            return;
        };
        let before = self.list_snapshots(id).into_iter().find(|snapshot| {
            snapshot.at >= recent && rank(&snapshot.version).is_some_and(|older| older < now)
        });
        let Some(before) = before else { return };
        let went = self.go_back_to(id, &before.name).await;
        self.trouble(
            Some(id),
            match went {
                Ok(()) => format!("Fuyu kept falling, so it went back to {}", before.version),
                Err(error) => format!("it could not go back to {}: {error}", before.version),
            },
        );
    }

    fn tidy_snapshots(&self, id: &str) {
        let oldest = files::now_ms().saturating_sub(self.limits.snapshots_for.as_millis() as u64);
        let mut versions = BTreeSet::new();
        for (index, old) in self.list_snapshots(id).into_iter().enumerate() {
            let again = !versions.insert(old.version);
            if index >= self.limits.snapshots && (again || old.at < oldest) {
                let _ = files::discard(&self.snapshots(id).join(old.name), &self.trash());
            }
        }
        let mut used: Vec<String> = self
            .list_snapshots(id)
            .into_iter()
            .map(|snapshot| snapshot.folder)
            .collect();
        used.extend(
            lock(&self.book)
                .roster
                .plugins
                .get(id)
                .map(|entry| entry.folder.clone()),
        );
        let Ok(folders) = std::fs::read_dir(self.packages().join(id)) else {
            return;
        };
        for folder in folders.flatten() {
            let name = format!("{id}/{}", folder.file_name().to_string_lossy());
            if !used.contains(&name) {
                let _ = files::discard(&folder.path(), &self.trash());
            }
        }
    }

    pub async fn uninstall(&self, id: &Arc<str>, keep_data: bool) -> Result<(), String> {
        let unit = self.unit(id).ok_or(GONE)?;
        let _one_at_a_time = unit.gate.lock_owned().await;
        if !lock(&self.book).roster.plugins.contains_key(&**id) {
            return Err(format!("{id} is not installed"));
        }
        self.ask_unit(id, |done| Msg::Off { why: None, done })
            .await?;
        self.put_back(Some(id), Undo::Everything).await;
        {
            let mut book = lock(&self.book);
            let written = book.roster.change(|roster| {
                roster.plugins.remove(&**id);
                roster.leave(id, &|thing| self.falls_back(thing));
            });
            written.map_err(described)?;
            book.roster.missing_runtime.remove(&**id);
            book.packages.remove(id);
            if let Some(unit) = book.units.remove(id) {
                let _ = unit.tx.send(Msg::Quit);
            }
        }
        self.close_files(id);
        let mut folders = vec![self.packages().join(&**id), self.tapes(id)];
        if keep_data {
            self.store.flush().await;
        } else {
            let forgotten = lock(&self.book).keys.forget(id);
            if let Err(error) = forgotten {
                self.trouble(Some(id), format!("its shortcuts were left behind: {error}"));
            }
            let forgets = lock(&self.systems).forgets();
            let plugin = Arc::clone(id);
            let failed = blocking(move || Ok(forget_all(forgets, &plugin))).await;
            for trouble in failed.unwrap_or_else(|error| vec![error]) {
                self.trouble(Some(id), format!("something was left behind: {trouble}"));
            }
            self.store.forget(&self.kept(id, "")).await;
            folders.extend([self.data(id), self.kept(id, ""), self.snapshots(id)]);
            let log = self.log_of(id);
            for path in [log.with_extension("old.log"), log] {
                self.store.forget(&path).await;
                folders.push(path);
            }
        }
        let trash = self.trash();
        let left = blocking(move || {
            let failed = folders.iter().filter_map(|folder| {
                files::discard(folder, &trash)
                    .err()
                    .map(|error| format!("{}: {error}", folder.display()))
            });
            Ok(failed.collect::<Vec<_>>())
        })
        .await?;
        for trouble in left {
            self.trouble(Some(id), format!("something was left behind: {trouble}"));
        }
        self.holder_changed();
        self.tell(News::Plugins);
        Ok(())
    }

    pub async fn finish_interrupted(&self) {
        let interrupted: Vec<(Arc<str>, String)> = {
            let book = lock(&self.book);
            let marked =
                book.roster.plugins.iter().filter_map(|(id, entry)| {
                    Some((Arc::from(id.as_str()), entry.updating.clone()?))
                });
            marked.collect()
        };
        for (id, name) in interrupted {
            let version = self
                .list_snapshots(&id)
                .into_iter()
                .find(|snapshot| snapshot.name == name);
            let result = match &version {
                Some(_) => self.restore(&id, &name).await,
                None => Err("the copy made before the update is gone".into()),
            };
            match result {
                Ok(()) => {
                    if let Some(before) = version {
                        let _ = lock(&self.book).roster.change(|roster| {
                            if let Some(entry) = roster.plugins.get_mut(&*id) {
                                entry.runtime = before.runtime;
                                entry.version = before.version;
                                entry.folder = before.folder;
                                entry.updating = None;
                                entry.comes_from(before.source);
                            }
                        });
                    }
                    self.trouble(
                        Some(&id),
                        "an update was cut off, so the version before it is back",
                    );
                }
                Err(error) => {
                    let _ = self.mark(&id, None);
                    self.trouble(
                        Some(&id),
                        format!(
                            "an update was cut off, and its data could not be put back: {error}"
                        ),
                    );
                }
            }
        }
    }

    pub fn status(&self, id: &str) -> Option<Status> {
        let status: Arc<Mutex<Status>> = Arc::clone(&lock(&self.book).units.get(id)?.status);
        let now = lock(&status).clone();
        Some(now)
    }
}

struct Target {
    package: Arc<Package>,
    folder: String,
    source: Option<Source>,
    restore: Option<String>,
    state: Option<Box<RawValue>>,
}

struct Before {
    entry: Entry,
    package: Arc<Package>,
    dismissed: bool,
}
