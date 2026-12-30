use std::{
    fmt,
    path::{Component, Path},
    sync::{Arc, Mutex, MutexGuard, Weak, atomic::Ordering},
};

use fuyu_api::{Command, PluginRuntime, Words};
use tokio::sync::mpsc::{UnboundedSender, WeakUnboundedSender};

use super::{Listed, Resolved, same_key};
use crate::{
    Kernel, Package, Source, Status, install::Gate, is_version, lock,
    shared::{Book, UnitHandle},
    unit::Msg,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyOutcome {
    Unchanged,
    Saved,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyError {
    Conflict,
    Unavailable,
    Busy,
    Invalid,
    Occupied { plugin: Arc<str>, command: String },
    SaveFailed,
}

#[derive(Clone)]
pub struct KeySnapshot(Arc<Snapshot>);

struct Snapshot {
    package: Weak<Package>,
    gate: Weak<Gate>,
    channel: WeakUnboundedSender<Msg>,
    since: u64,
    source: Source,
    revision: Weak<()>,
    plugin: Arc<str>,
    plugin_title: Words,
    runtime: PluginRuntime,
    command: Command,
    default_key: Option<String>,
    override_key: Option<String>,
    key: Option<String>,
    holds_key: bool,
    held_by: Option<Words>,
}

impl fmt::Debug for KeySnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeySnapshot")
            .field("plugin", &self.plugin())
            .field("command", &self.command().id)
            .finish_non_exhaustive()
    }
}

impl PartialEq for KeySnapshot {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.same_target(other)
                && self.0.revision.ptr_eq(&other.0.revision)
                && self.override_key() == other.override_key()
                && self.holds_key() == other.holds_key()
                && self.held_by() == other.held_by())
    }
}

impl KeySnapshot {
    pub fn plugin(&self) -> &str {
        &self.0.plugin
    }

    pub fn plugin_title(&self) -> &Words {
        &self.0.plugin_title
    }

    pub fn runtime(&self) -> PluginRuntime {
        self.0.runtime
    }

    pub fn command(&self) -> &Command {
        &self.0.command
    }

    pub fn default_key(&self) -> Option<&str> {
        self.0.default_key.as_deref()
    }

    pub fn override_key(&self) -> Option<&str> {
        self.0.override_key.as_deref()
    }

    pub fn key(&self) -> Option<&str> {
        self.0.key.as_deref()
    }

    pub fn holds_key(&self) -> bool {
        self.0.holds_key
    }

    pub fn held_by(&self) -> Option<&Words> {
        self.0.held_by.as_ref()
    }

    fn same_target(&self, other: &Self) -> bool {
        self.0.package.ptr_eq(&other.0.package)
            && self.0.gate.ptr_eq(&other.0.gate)
            && self.0.since == other.0.since
            && self.0.source == other.0.source
            && self.plugin() == other.plugin()
            && self.runtime() == other.runtime()
            && self.command() == other.command()
            && self.default_key() == other.default_key()
    }
}

impl Book {
    pub(crate) fn expire_key_edits(
        &mut self,
        package: Option<&Arc<Package>>,
        tx: &UnboundedSender<Msg>,
        status: &Arc<Mutex<Status>>,
    ) {
        let Some(package) = package else { return };
        let id = &package.id;
        let Some(unit) = self.units.get(id) else { return };
        if unit.tx.same_channel(tx)
            && Arc::ptr_eq(&unit.status, status)
            && self.packages.get(id).is_some_and(|installed| Arc::ptr_eq(installed, package))
        {
            self.keys.revisions.retain(|(plugin, _), _| plugin != id);
        }
    }
}

impl Kernel {
    fn key_status<'a>(&self, unit: &'a UnitHandle) -> Result<MutexGuard<'a, Status>, KeyError> {
        let status = lock(&unit.status);
        if matches!(*status, Status::Updating) {
            return Err(KeyError::Busy);
        }
        if self.0.closing.load(Ordering::SeqCst)
            || unit.tx.is_closed()
            || matches!(*status, Status::Broken { .. } | Status::Off { .. } | Status::NotNeeded)
        {
            return Err(KeyError::Unavailable);
        }
        Ok(status)
    }

    fn key_rows(&self, book: &mut Book) -> Resolved {
        book.keys.revisions.retain(|_, revision| Arc::weak_count(revision) > 0);
        let plugins = self.plugins_in(book);
        let active = plugins.iter().filter(|plugin| {
            book.roster.on(&plugin.id) && !matches!(plugin.status, Status::NotNeeded)
        });
        let commands = active.flat_map(|plugin| {
            plugin.manifest.iter()
                .flat_map(|manifest| &manifest.commands)
                .map(move |command| (Arc::clone(&plugin.id), command.clone()))
        });
        book.keys.resolve(book.own_commands.iter().cloned().chain(commands))
    }

    fn capture_key(
        &self,
        book: &mut Book,
        all: &Resolved,
        (index, row): (usize, &Listed),
    ) -> Result<KeySnapshot, KeyError> {
        let plugin = &row.plugin;
        let id = &row.command.id;
        let entry = book.roster.plugins.get(plugin.as_ref()).ok_or(KeyError::Unavailable)?;
        let unit = book.units.get(plugin).ok_or(KeyError::Unavailable)?;
        if entry.updating.is_some() {
            return Err(KeyError::Busy);
        }
        let _status = self.key_status(unit)?;
        let package = book.packages.get(plugin).ok_or(KeyError::Unavailable)?;
        let manifest = &package.manifest;
        if &package.id != plugin
            || manifest.id != plugin.as_ref()
            || manifest.version != entry.version
            || manifest.runtime != entry.runtime
            || !is_version(&entry.version)
            || entry.folder.is_empty()
            || !Path::new(&entry.folder).components().all(|c| matches!(c, Component::Normal(_)))
            || package.folder != self.0.packages().join(&entry.folder)
            || book.own_commands.iter().any(|(own, cmd)| own == plugin && cmd.id == *id)
        {
            return Err(KeyError::Unavailable);
        }
        let command = manifest.commands.get(index)
            .filter(|cmd| cmd.id == *id)
            .ok_or(KeyError::Unavailable)?;
        let held_by = row.key.as_deref()
            .filter(|_| !row.holds_key)
            .and_then(|key| all.holder(key))
            .map(|other| other.command.title.clone());
        let revision = book.keys.revisions.entry((Arc::clone(plugin), id.clone())).or_default();
        Ok(KeySnapshot(Arc::new(Snapshot {
            package: Arc::downgrade(package),
            gate: Arc::downgrade(&unit.gate),
            channel: unit.tx.downgrade(),
            since: entry.since,
            source: entry.source(),
            revision: Arc::downgrade(revision),
            plugin: Arc::clone(plugin),
            plugin_title: manifest.title.clone(),
            runtime: entry.runtime,
            command: command.clone(),
            default_key: row.command.key.clone(),
            override_key: book.keys.set.override_key(plugin, id).map(str::to_owned),
            key: row.key.clone(),
            holds_key: row.holds_key,
            held_by,
        })))
    }

    fn key_in(
        &self,
        book: &mut Book,
        all: &Resolved,
        plugin: &str,
        command: &str,
    ) -> Result<KeySnapshot, KeyError> {
        let row = all.plugin_rows(book.own_commands.len())
            .find(|(_, row)| &*row.plugin == plugin && row.command.id == command)
            .ok_or(KeyError::Unavailable)?;
        self.capture_key(book, all, row)
    }

    pub fn key_snapshots(&self) -> Vec<KeySnapshot> {
        let mut book = lock(&self.0.book);
        let all = self.key_rows(&mut book);
        all.plugin_rows(book.own_commands.len())
            .filter_map(|row| self.capture_key(&mut book, &all, row).ok())
            .collect()
    }

    pub fn key_snapshot(&self, plugin: &str, command: &str) -> Result<KeySnapshot, KeyError> {
        let mut book = lock(&self.0.book);
        let all = self.key_rows(&mut book);
        self.key_in(&mut book, &all, plugin, command)
    }

    pub fn set_key_if(
        &self,
        expected: &KeySnapshot,
        key: Option<&str>,
    ) -> Result<KeyOutcome, KeyError> {
        self.set_key_if_with_receipt(expected, key).map(|(outcome, _)| outcome)
    }

    pub fn set_key_if_with_receipt(
        &self,
        expected: &KeySnapshot,
        key: Option<&str>,
    ) -> Result<(KeyOutcome, Option<KeySnapshot>), KeyError> {
        let changing = self.0.changes.try_read().map_err(|_| KeyError::Busy)?;
        if key.is_some_and(|key| !key.is_empty() && same_key(key).is_none()) {
            return Err(KeyError::Invalid);
        }
        let plugin = expected.plugin();
        let command = &expected.command().id;
        let receipt = {
            let mut book = lock(&self.0.book);
            let unit = book.units.get(plugin).cloned().ok_or(KeyError::Unavailable)?;
            let _held = unit.gate.serial.try_lock().map_err(|_| KeyError::Busy)?;
            let all = self.key_rows(&mut book);
            let current = self.key_in(&mut book, &all, plugin, command)?;
            if !expected.same_target(&current)
                || !expected.0.channel.upgrade().is_some_and(|tx| tx.same_channel(&unit.tx))
            {
                return Err(KeyError::Conflict);
            }
            if key == current.override_key() {
                return Ok((KeyOutcome::Unchanged, None));
            }
            if expected.override_key() != current.override_key()
                || !expected.0.revision.ptr_eq(&current.0.revision)
            {
                return Err(KeyError::Conflict);
            }
            if let Some(other) = key.or(current.default_key()).and_then(|key| all.holder(key))
                && (&*other.plugin != plugin || other.command.id != *command)
            {
                return Err(KeyError::Occupied {
                    plugin: Arc::clone(&other.plugin),
                    command: other.command.id.clone(),
                });
            }
            let status = self.key_status(&unit)?;
            book.keys
                .change(|set| set.assign(plugin, command, key))
                .map_err(|_| KeyError::SaveFailed)?;
            drop(status);
            let after = self.key_rows(&mut book);
            self.key_in(&mut book, &after, plugin, command).ok().filter(|saved| {
                current.same_target(saved)
                    && saved.override_key() == key
                    && !current.0.revision.ptr_eq(&saved.0.revision)
            })
        };
        drop(changing);
        self.0.commands_changed();
        Ok((KeyOutcome::Saved, receipt))
    }
}

#[cfg(test)]
mod tests;
