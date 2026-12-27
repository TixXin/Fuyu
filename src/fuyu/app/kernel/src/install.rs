mod providers;
mod snapshot;

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use snapshot::Record;
use tokio::sync::{OwnedMutexGuard, oneshot, watch};

use crate::{
    files,
    ledger::Undo,
    lock,
    news::News,
    package::Package,
    roster::{Entry, Roster, Why},
    shared::{Shared, UnitHandle},
    source::{InstallError, Origin, Source},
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
const CANCELLED: &str = "the background update was cancelled by another operation";

type InstallGuard = (OwnedMutexGuard<()>, Option<watch::Receiver<()>>);

struct InstallCheck<'a> {
    expected: Option<&'a crate::Plugin>,
    missing_only: bool,
    from_market: bool,
}

impl crate::Kernel {
    pub async fn install_missing(
        &self, folder: PathBuf, source: Source, patience: Patience, off: bool,
    ) -> Result<Arc<str>, InstallError> {
        self.steadily(move |shared| async move {
            let check = InstallCheck { expected: None, missing_only: true, from_market: true };
            Ok(shared.install_if(folder, source, patience, off.then_some(Why::User), check).await)
        }).await?
    }
}

pub(crate) struct Gate {
    pub(crate) serial: Arc<tokio::sync::Mutex<()>>,
    interrupt: watch::Sender<()>,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            serial: Arc::default(),
            interrupt: watch::channel(()).0,
        }
    }
}

impl Gate {
    pub fn cancel_background(&self) {
        self.interrupt.send_replace(());
    }

    pub async fn lock_owned(&self) -> OwnedMutexGuard<()> {
        let mut waiting = std::pin::pin!(Arc::clone(&self.serial).lock_owned());
        std::future::poll_fn(|cx| {
            let guard = waiting.as_mut().poll(cx);
            self.interrupt.send_replace(());
            guard
        })
        .await
    }

    async fn background(&self) -> Result<InstallGuard, InstallError> {
        let mut cancel = self.interrupt.subscribe();
        let held = tokio::select! {
            biased;
            _ = cancel.changed() => return Err(InstallError::Failed(CANCELLED.into())),
            guard = Arc::clone(&self.serial).lock_owned() => guard,
        };
        Ok((held, Some(cancel)))
    }
}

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
        let mut book = lock(&self.book);
        if let Some(unit) = book.units.get(id) {
            return Some(unit.clone());
        }
        let unit = Unit::spawn(Arc::clone(id), &self.arc()?);
        book.units.insert(Arc::clone(id), unit.clone());
        Some(unit)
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

    fn may_update(&self, id: &str) -> Result<(), String> {
        let book = lock(&self.book);
        let entry = book.roster.plugins.get(id)
            .ok_or_else(|| format!("{id} is not installed"))?;
        if entry.updating.is_some() {
            return Err(format!("{id} is waiting for its data to be restored"));
        }
        Ok(())
    }

    pub fn read_again(&self, id: &Arc<str>) -> Result<(), String> {
        self.may_update(id)?;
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
        lock(&self.book).packages.insert(Arc::clone(id), Arc::new(package));
        self.tell(News::Plugins);
        Ok(())
    }

    pub fn holder_changed(&self) {
        self.holder_changed_after(&[]);
    }

    fn holder_changed_after(&self, before: &[String]) {
        let services: BTreeSet<String> = {
            let book = lock(&self.book);
            let all = book.packages.values()
                .flat_map(|package| &package.manifest.provides)
                .chain(before);
            all.cloned().collect()
        };
        let services: Vec<_> = services.into_iter().collect();
        self.services_changed(&services);
        for service in services {
            let now = self.publisher(&service);
            let nudged = self.hub.provider_changed(&|name| name == service, now.as_deref());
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

    async fn staged(&self, from: PathBuf) -> Result<Package, InstallError> {
        let staging = self.packages().join(".staging").join(files::unused_name());
        tokio::task::spawn_blocking(move || {
            let found = Package::read_for_install(&from)?;
            if !found.runs_here() {
                return Err(InstallError::Refused(format!("{} does not run on this system", found.id)));
            }
            let copied = files::copy_tree(&from, &staging, &|_| false)
                .map_err(|error| InstallError::Failed(described(error)))
                .and_then(|()| Package::read_for_install(&staging));
            if copied.is_err() {
                let _ = std::fs::remove_dir_all(&staging);
            }
            copied
        })
        .await
        .map_err(described)?
    }

    fn sync_holders(&self, roster: &mut Roster, package: &Package, restore: Option<&Record>) {
        let positions = restore.map(|record| &record.positions);
        let falls_back = |key: &str| self.falls_back(key);
        roster.sync_holders(package, positions, &falls_back);
    }

    pub async fn install(
        &self, from: PathBuf, source: Source, patience: Patience, off: Option<Why>,
        expected: Option<crate::Plugin>, from_market: bool,
    ) -> Result<Arc<str>, InstallError> {
        let check = InstallCheck { expected: expected.as_ref(), missing_only: false, from_market };
        self.install_if(from, source, patience, off, check).await
    }

    async fn install_if(
        &self, from: PathBuf, source: Source, patience: Patience, off: Option<Why>,
        check: InstallCheck<'_>,
    ) -> Result<Arc<str>, InstallError> {
        let _changing = self.changes.read().await;
        if self.closing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(GONE.to_owned().into());
        }
        let checked = match (check.expected, patience) {
            (Some(was), Patience::Background) => {
                let unit = lock(&self.book).units.get(&was.id).cloned()
                    .ok_or(InstallError::Changed)?;
                let held = unit.gate.background().await?;
                self.installed_for(&was.id, Some(was))?;
                Some(held)
            }
            _ => self.update_guard(check.expected).await?.map(|held| (held, None)),
        };
        let package = self.staged(from).await?;
        let staging = package.folder.clone();
        let origin = self.origin(source, &package, check.from_market).await;
        let result = self.put_staged(package, origin, patience, off, check, checked).await;
        if result.is_err() {
            let _ = files::discard(&staging, &self.trash());
        }
        result
    }

    async fn put_staged(
        &self, package: Package, origin: Origin, patience: Patience, off: Option<Why>,
        check: InstallCheck<'_>, checked: Option<InstallGuard>,
    ) -> Result<Arc<str>, InstallError> {
        let id = Arc::clone(&package.id);
        if self.closing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(GONE.to_owned().into());
        }
        origin.source.may_bring(&id).map_err(InstallError::Refused)?;
        if !package.runs_here() {
            return Err(InstallError::Refused(format!("{id} does not run on this system")));
        }
        let (_one_at_a_time, interrupt) = if let Some(checked) = checked {
            checked
        } else {
            let unit = self.unit(&id).ok_or_else(|| GONE.to_owned())?;
            let held = match patience {
                Patience::User => (unit.gate.lock_owned().await, None),
                Patience::Background => unit.gate.background().await?,
            };
            if !self.same_unit(&id, &unit) {
                return Err(format!("{id} was uninstalled").into());
            }
            held
        };
        let installed = self.installed_for(&id, check.expected)?;
        if installed && check.missing_only {
            return Err(InstallError::Changed);
        }
        if installed {
            self.may_update(&id)?;
            self.ask_unit(&id, Msg::Released).await??;
        } else {
            self.finish_cleanup(&id).await?;
        }
        let name = format!("{id}/{}-{}", package.manifest.version, files::unused_name());
        let folder = self.folder_of(&name);
        let placed = blocking(move || {
            files::rename(&package.folder, &folder).map_err(described)?;
            Ok(Package::read_for_install(&folder))
        })
        .await?;
        let result = match placed {
            Ok(package) if package.id != id => Err(InstallError::Refused("the staged plugin changed".into())),
            Ok(package) if patience == Patience::Background
                && lock(&self.book).roster.plugins.get(&*id)
                    .is_some_and(|old| old.runtime != package.manifest.runtime) =>
            {
                Err(InstallError::Refused(
                    "插件类型变了，请手动更新 / Update manually to change runtime".into(),
                ))
            }
            Ok(package) if installed => self.update(Arc::new(package), name.clone(), origin, interrupt, off).await,
            Ok(package) => self.first(package, name.clone(), origin, off).map_err(InstallError::from),
            Err(error) => Err(error),
        };
        if result.is_err() {
            let _ = files::discard(&self.folder_of(&name), &self.trash());
        }
        self.tell(News::Plugins);
        result.map(|()| id)
    }

    fn first(&self, package: Package, folder: String, origin: Origin, off: Option<Why>) -> Result<(), String> {
        let id = Arc::clone(&package.id);
        let mut entry = Entry {
            runtime: package.manifest.runtime,
            version: package.manifest.version.clone(),
            folder,
            official: false,
            market: false,
            market_digest: origin.market_digest,
            developer: None,
            off: off.clone(),
            since: files::now_ms(),
            updating: None,
            extra: Default::default(),
        };
        entry.comes_from(Some(origin.source));
        let mut book = lock(&self.book);
        let written = book.roster.change(|roster| {
            roster.plugins.insert(id.to_string(), entry);
            roster.paused.remove(&*id);
            roster.dismiss(&id);
            self.sync_holders(roster, &package, None);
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
            self.holder_changed();
        }
        Ok(())
    }

    async fn update(
        &self, new: Arc<Package>, folder: String, origin: Origin,
        interrupt: Option<watch::Receiver<()>>, off: Option<Why>,
    ) -> Result<(), InstallError> {
        let id = Arc::clone(&new.id);
        if let Some(why) = off.as_ref()
            && !matches!(self.status(&id), Some(Status::Off { why: Some(_) }))
        {
            let prior = lock(&self.book).roster.plugins.get(&*id).and_then(|entry| entry.off.clone());
            self.turn_off_locked(&id, prior.unwrap_or_else(|| why.clone())).await?;
        }
        let (before, state) = self.pause_and_copy(&id, interrupt).await?;
        self.swap(
            &id,
            Target {
                package: new,
                folder,
                source: Some(origin.source),
                market_digest: origin.market_digest,
                restore: None,
                state,
                forgive: off.is_none(),
            },
            &before,
            off.is_some(),
        )
        .await?;
        self.tidy_snapshots(&id);
        Ok(())
    }

    async fn pause_and_copy(
        &self,
        id: &Arc<str>,
        interrupt: Option<watch::Receiver<()>>,
    ) -> Result<(Record, Option<Box<RawValue>>), String> {
        let running = match self.status(id) {
            Some(Status::Off { why: None }) => lock(&self.book).roster.on(id),
            None | Some(Status::Off { .. } | Status::NotNeeded | Status::Broken { .. }) => false,
            _ => true,
        };
        let state = if running {
            let patience = interrupt.is_none().then_some(self.limits.update_wait);
            let (done, mut rested) = oneshot::channel();
            if !self.send(id, Msg::Rest { patience, done }) {
                return Err(GONE.into());
            }
            if let Some(mut interrupt) = interrupt {
                tokio::select! {
                    state = &mut rested => state.map_err(|_| GONE)?,
                    _ = interrupt.changed() => {
                        self.send(id, Msg::CancelBackground);
                        rested.await.map_err(|_| CANCELLED)?
                    }
                }
            } else {
                rested.await.map_err(|_| GONE)?
            }
        } else {
            self.saved_state(id)
        };
        self.runner.wait_stopped(id).await;
        let copied = self.copy_data(id).await;
        match copied {
            Ok(snapshot) => Ok((snapshot, state)),
            Err(error) => {
                if matches!(self.status(id), Some(Status::Updating)) {
                    self.back(id, state, None).await;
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

    async fn back(&self, id: &Arc<str>, state: Option<Box<RawValue>>, restore: Option<Status>) {
        let package = lock(&self.book).packages.get(id).cloned();
        if package.is_some() || restore.is_some() {
            let _ = self.ask_unit(id, |done| Msg::Back { package, state, restore, done }).await;
        }
    }

    fn mark(&self, id: &str, snapshot: Option<&str>) -> Result<(), String> {
        let written = lock(&self.book).roster.change(|roster| {
            if let Some(entry) = roster.plugins.get_mut(id) {
                entry.updating = snapshot.map(str::to_owned);
            }
        });
        written.map_err(described)
    }

    async fn swap(&self, id: &Arc<str>, mut target: Target, before: &Record, keep_off: bool) -> Result<(), InstallError> {
        let old_state = self.saved_state(id);
        let provided = lock(&self.book)
            .packages
            .get(id)
            .map(|package| package.manifest.provides.clone())
            .unwrap_or_default();
        let status = self.status(id);
        let was_updating = matches!(status, Some(Status::Updating));
        let trying = self.should_try(id, &target.package, was_updating, keep_off);
        if let Err(error) = self.mark(id, Some(&before.about.name)) {
            if was_updating {
                self.back(id, old_state, None).await;
            }
            let _ = files::discard(&self.snapshots(id).join(&before.about.name), &self.trash());
            return Err(format!("nothing was changed: {error}").into());
        }
        let mut must_stop = false;
        let tried = async {
            if let Some(record) = &target.restore {
                self.restore(id, record).await?;
            }
            if trying {
                let state = if target.restore.is_some() {
                    self.saved_state(id)
                } else {
                    target.state.take()
                };
                let package = Arc::clone(&target.package);
                let forgets = self.is_elsewhere(id, target.source.as_ref());
                self.ask_unit(id, |done| Msg::Try {
                    package,
                    source: target.source.clone(),
                    state,
                    forgets,
                    done,
                })
                .await??;
                must_stop = true;
                self.ask_unit(id, |done| Msg::Accept {
                    target: Box::new(target),
                    done,
                })
                .await?
                .map(|()| false)
                .map_err(|why| match why.as_str() {
                    "it stopped just after it was started" => InstallError::Refused(why),
                    _ => InstallError::Failed(why),
                })
            } else {
                self.commit(id, &target).map_err(InstallError::from)
            }
        }
        .await;
        match tried {
            Ok(forgiven) => {
                if !trying && !keep_off && (forgiven || matches!(status, Some(Status::NotNeeded | Status::Broken { .. })))
                    && lock(&self.book).roster.enabled(id)
                {
                    self.wake(id);
                }
                self.holder_changed_after(&provided);
                Ok(())
            }
            Err(error) => {
                let restore = (!was_updating).then_some(status).flatten();
                let back = trying.then_some((old_state, restore));
                Err(self.give_up(id, before, back, must_stop, error).await)
            }
        }
    }

    async fn give_up(
        &self, id: &Arc<str>, before: &Record, back: Option<(Option<Box<RawValue>>, Option<Status>)>,
        must_stop: bool, error: InstallError,
    ) -> InstallError {
        let restored = async {
            if must_stop {
                let _ = self.ask_unit(id, |done| Msg::Rest { patience: Some(Duration::ZERO), done }).await?;
            }
            self.runner.wait_stopped(id).await;
            self.restore(id, before).await?;
            self.mark(id, None)
        }
        .await;
        match restored {
            Ok(()) => {
                if let Some((state, status)) = back {
                    self.back(id, state, status).await;
                }
                let _ = files::discard(&self.snapshots(id).join(&before.about.name), &self.trash());
                error.rolled_back()
            }
            Err(trouble) => {
                let why = format!(
                    "the new version did not work ({}), and its data could not be put back: {trouble}",
                    error.message()
                );
                self.blocked(id, why.clone());
                InstallError::Failed(why)
            }
        }
    }

    pub(crate) fn commit(&self, id: &Arc<str>, target: &Target) -> Result<bool, String> {
        let mut forgiven = false;
        let mut book = lock(&self.book);
        let written = book.roster.change(|roster| {
            let mut same = false;
            if let Some(entry) = roster.plugins.get_mut(&**id) {
                entry.runtime = target.package.manifest.runtime;
                entry.version.clone_from(&target.package.manifest.version);
                entry.folder.clone_from(&target.folder);
                same = entry.comes_from(target.source.clone());
                entry.market_digest.clone_from(&target.market_digest);
                entry.updating = None;
                if target.forgive && matches!(entry.off, Some(Why::Faults { .. })) {
                    entry.off = None;
                    forgiven = true;
                }
            }
            self.sync_holders(roster, &target.package, target.restore.as_ref());
            if !same {
                roster.lapse(id);
            }
        });
        written.map_err(described)?;
        if target.package.code.is_none() || self.runner.available(target.package.manifest.runtime) {
            book.roster.missing_runtime.remove(&**id);
        }
        book.packages.insert(Arc::clone(id), Arc::clone(&target.package));
        Ok(forgiven)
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

    fn snapshot_package(&self, id: &str, about: &Snapshot) -> Result<Package, String> {
        let package = Package::installed(&self.folder_of(&about.folder), id, about.runtime)?;
        if package.manifest.version != about.version {
            return Err("the previous package does not match its snapshot".into());
        }
        Ok(package)
    }

    pub async fn go_back_to(&self, id: &Arc<str>, name: &str) -> Result<(), String> {
        let _changing = self.changes.read().await;
        if self.closing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(GONE.into());
        }
        let unit = self.unit(id).ok_or(GONE)?;
        let _one_at_a_time = unit.gate.lock_owned().await;
        if !self.same_unit(id, &unit) {
            return Err(format!("{id} was uninstalled"));
        }
        self.may_update(id)?;
        self.ask_unit(id, Msg::Released).await??;
        let chosen = self.record(id, name)?;
        let package = Arc::new(self.snapshot_package(id, &chosen.about)?);
        let (before, state) = self.pause_and_copy(id, None).await?;
        let target = Target {
            package,
            folder: chosen.about.folder.clone(),
            source: chosen.about.source.clone(),
            market_digest: chosen.market_digest.clone(),
            restore: Some(chosen),
            state,
            forgive: true,
        };
        self.swap(id, target, &before, false).await.map_err(InstallError::message)?;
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
        let _changing = self.changes.read().await;
        let unit = self.unit(id).ok_or(GONE)?;
        let _one_at_a_time = unit.gate.lock_owned().await;
        if !self.same_unit(id, &unit) {
            return Err(format!("{id} was uninstalled"));
        }
        if keep_data {
            self.may_update(id)?;
        }
        if !lock(&self.book).roster.plugins.contains_key(&**id) {
            if lock(&self.systems).forgetting(id) {
                return self.finish_cleanup(id).await.map(drop);
            }
            return Err(format!("{id} is not installed"));
        }
        self.ask_unit(id, |done| Msg::Off { why: None, done })
            .await??;
        self.close_files(id).await?;
        self.put_back(Some(id), Undo::Everything).await;
        let removed = {
            let mut book = lock(&self.book);
            let written = book.roster.change(|roster| {
                roster.plugins.remove(&**id);
                roster.leave(id, &|thing| self.falls_back(thing));
            });
            written.map_err(described)?;
            book.roster.missing_runtime.remove(&**id);
            let _ = unit.tx.send(Msg::Quit);
            book.packages.remove(id)
        };
        let mut folders = vec![self.packages().join(&**id), self.tapes(id)];
        let mut forgotten_elsewhere = Ok(());
        if keep_data {
            self.store.flush().await;
        } else {
            let forgotten = lock(&self.book).keys.forget(id);
            if let Err(error) = forgotten {
                self.trouble(Some(id), format!("its shortcuts were left behind: {error}"));
            }
            forgotten_elsewhere = self.forget_elsewhere(id).await;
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
        .await;
        lock(&self.book).units.remove(id);
        for trouble in left? {
            self.trouble(Some(id), format!("something was left behind: {trouble}"));
        }
        self.holder_changed_after(removed.as_ref().map_or(&[], |p| p.manifest.provides.as_slice()));
        self.tell(News::Plugins);
        forgotten_elsewhere
    }

    pub fn status(&self, id: &str) -> Option<Status> {
        let status: Arc<Mutex<Status>> = Arc::clone(&lock(&self.book).units.get(id)?.status);
        let now = lock(&status).clone();
        Some(now)
    }
}

pub(crate) struct Target {
    package: Arc<Package>,
    folder: String,
    source: Option<Source>,
    market_digest: Option<String>,
    restore: Option<Record>,
    state: Option<Box<RawValue>>,
    forgive: bool,
}
