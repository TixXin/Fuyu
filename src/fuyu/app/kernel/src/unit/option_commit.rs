use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    ops::Deref,
    sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError, Weak},
};

use fuyu_api::{Failure, SettingKind};
use serde_json::Value;
use tokio::sync::mpsc;

use super::{Msg, OptionRequest, Package, Unit, UnitHandle, not_ready};
use crate::{install::Gate, lock, shared::Book};

mod batch;
#[cfg(test)]
mod tests;

type Values = BTreeMap<String, Value>;

#[derive(Default)]
pub(crate) struct OptionCommits(RwLock<Commits>);

impl OptionCommits {
    fn read(&self) -> Result<RwLockReadGuard<'_, Commits>, Failure> {
        match self.0.try_read() {
            Ok(commits) => Ok(commits),
            Err(TryLockError::WouldBlock) => Err(busy()),
            Err(TryLockError::Poisoned(error)) => Ok(error.into_inner()),
        }
    }

    fn write(&self) -> RwLockWriteGuard<'_, Commits> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Default)]
struct Commits {
    saved: Option<Dependencies>,
    saving: Option<Dependencies>,
}

struct Dependencies {
    package: Weak<Package>,
    channel: mpsc::WeakUnboundedSender<Msg>,
    values: Values,
}

impl Dependencies {
    fn read(unit: &UnitHandle, package: &Arc<Package>, raw: &Values) -> Option<Self> {
        let settings = &package.manifest.settings;
        let keys: BTreeSet<_> = settings.iter()
            .filter(|field| field.extra.contains_key("options_from"))
            .filter_map(|field| field.extra.get("depends_on")?.as_array())
            .flatten().filter_map(Value::as_str).collect();
        if keys.is_empty() {
            return None;
        }
        let values = settings.iter()
            .filter(|field| keys.contains(field.key.as_str())
                && !matches!(field.kind, SettingKind::Password | SettingKind::Unknown)
                && !field.extra.contains_key("secret_id"))
            .map(|field| (field.key.clone(), raw.get(&field.key).unwrap_or(&field.default).clone()))
            .collect();
        Some(Self { package: Arc::downgrade(package), channel: unit.tx.downgrade(), values })
    }

    fn belongs_to(&self, package: &Arc<Package>, channel: &mpsc::UnboundedSender<Msg>) -> bool {
        self.package.ptr_eq(&Arc::downgrade(package))
            && self.channel.upgrade().is_some_and(|tx| tx.same_channel(channel))
    }
}

fn busy() -> Failure {
    Failure::new("busy", "the plugin settings are being updated")
}

fn stale() -> Failure {
    Failure::new(Failure::PEER_GONE, "the plugin was replaced")
}

impl Commits {
    fn check(&self, request: &BoundOptions, unit: Option<&Unit>) -> Result<(), Failure> {
        let here = |view: &&Dependencies| view.belongs_to(&request.package, &request.channel);
        let saved = self.saved.as_ref().filter(here);
        let saving = self.saving.as_ref().filter(here);
        let changed = |view: &Dependencies| request.dependencies_changed(&view.values);
        let outdated = saved.is_some_and(changed);
        if saving.is_some_and(|next| changed(next) != outdated) {
            return Err(busy());
        }
        if outdated {
            return Err(Failure::new(Failure::CANCELLED, "settings changed"));
        }
        if saved.is_some() && unit.is_some_and(|unit| request.dependencies_changed(&unit.settings)) {
            return Err(busy());
        }
        Ok(())
    }
}

impl UnitHandle {
    pub(crate) fn save_settings(
        &self, package: &Arc<Package>, raw: &Values, save: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        let options = &self.gate.options;
        let next = Dependencies::read(self, package, raw);
        let unchanged = options.read().is_ok_and(|state| match (&state.saved, &next) {
            (None, None) => true,
            (Some(old), Some(new)) => old.belongs_to(package, &self.tx) && old.values == new.values,
            _ => false,
        });
        if unchanged {
            return save();
        }
        options.write().saving = next;
        let result = save();
        let mut commits = options.write();
        let mut next = commits.saving.take();
        if result.is_ok() {
            std::mem::swap(&mut commits.saved, &mut next);
        }
        drop(commits);
        result
    }
}

pub(crate) struct BoundOptions {
    channel: mpsc::UnboundedSender<Msg>,
    gate: Weak<Gate>,
    request: OptionRequest,
}

impl Deref for BoundOptions {
    type Target = OptionRequest;

    fn deref(&self) -> &Self::Target {
        &self.request
    }
}

impl BoundOptions {
    pub(crate) fn new(unit: &UnitHandle, request: OptionRequest) -> Self {
        Self { channel: unit.tx.clone(), gate: Arc::downgrade(&unit.gate), request }
    }

    pub(crate) fn check_committed(&self, unit: &UnitHandle) -> Result<(), Failure> {
        if self.query.values.is_empty() {
            return Ok(());
        }
        unit.gate.options.read()?.check(self, None)
    }

    pub(crate) fn check_target(&self, package: &Arc<Package>, handle: &UnitHandle) -> Result<(), Failure> {
        if !Arc::ptr_eq(package, &self.package) || !self.channel.same_channel(&handle.tx)
            || !self.gate.ptr_eq(&Arc::downgrade(&handle.gate))
        {
            return Err(stale());
        }
        Ok(())
    }

    fn check_unit<'a>(&self, unit: &Unit, book: &'a Book) -> Result<&'a UnitHandle, Failure> {
        let Some((package, current)) = book.press_target(&unit.id) else {
            return Err(not_ready(&unit.id, "is not available"));
        };
        self.check_target(package, current)?;
        if !current.tx.same_channel(&unit.tx) || !Arc::ptr_eq(&current.status, &unit.status)
            || !unit.package.as_ref().is_some_and(|active| Arc::ptr_eq(active, package))
        {
            return Err(stale());
        }
        if unit.is_closing() || unit.trial.is_some() {
            return Err(not_ready(&unit.id, "is not available"));
        }
        Ok(current)
    }
}

impl Unit {
    pub(super) fn load_settings(&self, package: &Arc<Package>) -> Values {
        let handle = lock(&self.shared.book).units.get(&self.id)
            .filter(|unit| unit.tx.same_channel(&self.tx)).cloned();
        let raw = {
            let _writing = lock(&self.shared.setting);
            let raw = self.shared.settings_paper(&self.id).map(|(_, values)| values);
            if let Some(unit) = handle {
                let saved = raw.as_ref().ok().and_then(|values| Dependencies::read(&unit, package, values));
                unit.gate.options.write().saved = saved;
            }
            raw
        };
        package.settings(&raw.unwrap_or_else(|error| {
            self.shared.trouble(
                Some(&self.id),
                format!("its settings could not be read, so the defaults are used: {error}"),
            );
            Values::new()
        }))
    }

    pub(super) fn admit_committed_options(&mut self, request: &BoundOptions) -> Result<(), Failure> {
        {
            let book = lock(&self.shared.book);
            let current = request.check_unit(self, &book)?;
            if !request.query.values.is_empty() {
                current.gate.options.read()?.check(request, Some(self))?;
            }
        }
        self.admit_options(request)
    }
}
