mod chunk;
mod index;
mod memory;
mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{collections::BTreeSet, path::Path, sync::Arc};

use app_system_base::{
    Code, Error, Result,
    trace::{Tracer, What, record},
};
use fuyu_system_machine::secrets::{MAX_NAMES, MAX_VALUE_LENGTH, name_fits, value_fits};

pub use memory::MemoryVault;
pub use service::SecretsService;

use self::{chunk::Pieces, index::Index};
use crate::turns::Turns;

pub const RELEASE_SPACE: &str = "com.tixxin.fuyu.";

const MAX_PLUGIN_LENGTH: usize = 214;
const KEYS: &str = "/keys";

pub fn room_for_keys(plugin: &str) -> String {
    format!("{plugin}{KEYS}")
}

pub trait Vault: Send + Sync {
    fn room(&self) -> usize;
    fn read(&self, service: &str, account: &str) -> Result<Option<String>>;
    fn write(&self, service: &str, account: &str, value: &str) -> Result<()>;
    fn delete(&self, service: &str, account: &str) -> Result<()>;
    fn accounts(&self, service: &str) -> Result<Option<Vec<String>>>;
}

struct Inner {
    vault: Arc<dyn Vault>,
    index: Index,
    carried: Index,
    space: String,
    trace: Tracer,
    turns: Turns,
}

#[derive(Clone)]
pub struct Secrets {
    inner: Arc<Inner>,
}

impl Secrets {
    pub fn new(vault: Arc<dyn Vault>, folder: &Path, space: &str, trace: Tracer) -> Self {
        let inner = Inner {
            vault,
            index: Index::new(folder),
            carried: Index::carried(folder),
            space: space.to_owned(),
            trace,
            turns: Turns::default(),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn get(&self, caller: &str, plugin: Option<&str>, name: &str) -> Result<String> {
        self.get_checked(caller, plugin, name, |_, _| Ok(()))
    }

    pub(super) fn get_checked(
        &self,
        caller: &str,
        plugin: Option<&str>,
        name: &str,
        allow: impl FnOnce(&str, bool) -> Result<()>,
    ) -> Result<String> {
        check_plugin(caller)?;
        let target = reachable(caller, plugin)?;
        let service = self.service(target)?;
        check_name(name)?;
        let value = {
            let turn = self.inner.turns.of(target);
            let _turn = turn.take();
            let value = self.whole(&service, name)?;
            if value.is_some() {
                let _ = self.inner.index.add(target, name);
            }
            value
        };
        let value = value.ok_or_else(|| Error::not_found("no secret of that name"))?;
        let other = target != caller;
        allow(&value, other)?;
        if other {
            let detail = format!("{target}/{name}");
            record(&self.inner.trace, caller, What::OtherSecret, detail);
        }
        Ok(value)
    }

    pub fn list(&self, caller: &str, plugin: Option<&str>) -> Result<Vec<String>> {
        check_plugin(caller)?;
        let target = reachable(caller, plugin)?;
        let service = self.service(target)?;
        let names = {
            let turn = self.inner.turns.of(target);
            let _turn = turn.take();
            self.names(target, &service)?
        };
        if target != caller && !names.is_empty() {
            record(&self.inner.trace, caller, What::OtherSecret, target);
        }
        Ok(names.into_iter().collect())
    }

    pub fn set(&self, plugin: &str, name: &str, value: &str) -> Result<()> {
        let service = self.service(plugin)?;
        check_name(name)?;
        if !value_fits(value) {
            return Err(Error::invalid(format!(
                "a secret holds 1 to {MAX_VALUE_LENGTH} characters"
            )));
        }
        let turn = self.inner.turns.of(plugin);
        let _turn = turn.take();
        let held = self.accounts(&service)?;
        let listed = held.is_some();
        let mut names = match held {
            Some(held) => held.into_iter().collect(),
            None => self.inner.index.names(plugin)?,
        };
        names.retain(|name| name_fits(name));
        let known = names.contains(name);
        if !known {
            if names.iter().any(|held| held.eq_ignore_ascii_case(name)) {
                return Err(Error::invalid(
                    "another secret differs from this name only in case",
                ));
            }
            if names.len() >= MAX_NAMES {
                return Err(Error::busy(format!(
                    "a plugin keeps at most {MAX_NAMES} secrets"
                )));
            }
        }
        let old = self.pieces(&service, name)?;
        let added = match self.inner.index.add(plugin, name) {
            Ok(added) => added,
            Err(error) if listed && error.code == Code::Damaged => false,
            Err(error) => return Err(error),
        };
        let written = self.write(&service, name, value, old);
        if written.is_err() && added && !known {
            let _ = self.inner.index.drop_name(plugin, name);
        }
        written
    }

    pub fn remove(&self, plugin: &str, name: &str) -> Result<()> {
        let service = self.service(plugin)?;
        check_name(name)?;
        let turn = self.inner.turns.of(plugin);
        let _turn = turn.take();
        let mut accounts = BTreeSet::new();
        if let Some(pieces) = self.pieces(&service, name)? {
            accounts.extend(pieces.accounts(name));
        }
        let held = self.accounts(&service)?;
        let listed = held.is_some();
        if let Some(held) = held {
            let start = format!("{name}:");
            accounts.extend(held.into_iter().filter(|held| held.starts_with(&start)));
        }
        for account in accounts.iter().map(String::as_str).chain([name]) {
            self.delete(&service, account)?;
        }
        match self.inner.index.drop_name(plugin, name) {
            Err(error) if listed && error.code == Code::Damaged => Ok(()),
            other => other.map(drop),
        }
    }

    pub fn was_carried(&self, plugin: &str, place: &str, name: &str) -> Result<bool> {
        check_plugin(plugin)?;
        let turn = self.inner.turns.of(plugin);
        let _turn = turn.take();
        Ok(self.inner.carried.names(plugin)?.contains(&format!("{place}/{name}")))
    }

    pub fn mark_carried(&self, plugin: &str, place: &str, name: &str) -> Result<()> {
        check_plugin(plugin)?;
        check_name(place)?;
        check_name(name)?;
        let turn = self.inner.turns.of(plugin);
        let _turn = turn.take();
        self.inner.carried.add(plugin, &format!("{place}/{name}")).map(drop)
    }

    pub fn inherit(&self, plugin: &str, name: &str) -> Result<()> {
        check_plugin(plugin)?;
        check_name(name)?;
        let turn = self.inner.turns.of(plugin);
        let _turn = turn.take();
        if self.inner.carried.names(plugin)?.contains(name) {
            return Ok(());
        }
        self.inner.index.add(plugin, name)?;
        self.inner.carried.add(plugin, name).map(drop)
    }

    pub fn purge(&self, plugin: &str) -> Result<()> {
        let service = self.service(plugin)?;
        let turn = self.inner.turns.of(plugin);
        let _turn = turn.take();
        let mut kept = BTreeSet::new();
        let mut failure = None;
        let held = self.accounts(&service)?;
        let listed = held.is_some();
        let accounts: BTreeSet<String> = match held {
            Some(held) => held.into_iter().collect(),
            None => {
                let mut accounts = BTreeSet::new();
                let mut names = self.inner.index.names(plugin)?;
                names.retain(|name| name_fits(name));
                for name in names {
                    match self.pieces(&service, &name) {
                        Ok(pieces) => {
                            let pieces = pieces.into_iter();
                            accounts.extend(pieces.flat_map(|pieces| pieces.accounts(&name)));
                            accounts.insert(name);
                        }
                        Err(error) => {
                            kept.insert(name);
                            failure.get_or_insert(error);
                        }
                    }
                }
                accounts
            }
        };
        for account in accounts.iter().rev() {
            if kept.contains(account) {
                continue;
            }
            if let Err(error) = self.delete(&service, account) {
                let name = account.split(':').next().unwrap_or(account);
                kept.insert(name.to_owned());
                failure.get_or_insert(error);
            }
        }
        let saved = self.inner.index.keep(plugin, kept);
        let forgotten = self.inner.carried.keep(plugin, BTreeSet::new());
        match failure {
            Some(error) => Err(error),
            None if listed => forgotten.map(drop),
            None => saved.and(forgotten).map(drop),
        }
    }

    fn service(&self, plugin: &str) -> Result<String> {
        check_plugin(plugin)?;
        Ok(format!("{}plugin.{plugin}", self.inner.space))
    }

    fn names(&self, plugin: &str, service: &str) -> Result<BTreeSet<String>> {
        let mut names = match self.accounts(service)? {
            Some(held) => held.into_iter().collect(),
            None => self.inner.index.names(plugin)?,
        };
        names.retain(|name| name_fits(name));
        Ok(names)
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        self.inner.vault.read(service, account).map_err(refused)
    }

    fn delete(&self, service: &str, account: &str) -> Result<()> {
        self.inner.vault.delete(service, account).map_err(refused)
    }

    fn accounts(&self, service: &str) -> Result<Option<Vec<String>>> {
        self.inner.vault.accounts(service).map_err(refused)
    }

    fn pieces(&self, service: &str, name: &str) -> Result<Option<Pieces>> {
        match self.read(service, name) {
            Ok(entry) => Ok(entry.as_deref().and_then(Pieces::of)),
            Err(error) if error.code == Code::Damaged => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn whole(&self, service: &str, name: &str) -> Result<Option<String>> {
        read_whole(&*self.inner.vault, service, name)
    }

    fn write(&self, service: &str, name: &str, value: &str, old: Option<Pieces>) -> Result<()> {
        let vault = &self.inner.vault;
        let room = vault.room();
        if chunk::size(value) <= room && Pieces::of(value).is_none() {
            vault.write(service, name, value).map_err(refused)?;
            self.discard(service, name, old);
            return Ok(());
        }
        let parts = chunk::split(value, room);
        let new = Pieces {
            count: parts.len(),
            turned: old.is_some_and(|old| !old.turned),
        };
        let written = new
            .accounts(name)
            .zip(parts)
            .try_for_each(|(account, part)| vault.write(service, &account, part))
            .and_then(|()| vault.write(service, name, &new.entry()));
        if let Err(error) = written {
            self.discard(service, name, Some(new));
            return Err(refused(error));
        }
        self.discard(service, name, old);
        Ok(())
    }

    fn discard(&self, service: &str, name: &str, pieces: Option<Pieces>) {
        for account in pieces.into_iter().flat_map(|pieces| pieces.accounts(name)) {
            let _ = self.inner.vault.delete(service, &account);
        }
    }
}

pub fn read_whole(vault: &dyn Vault, service: &str, name: &str) -> Result<Option<String>> {
    let Some(entry) = vault.read(service, name).map_err(refused)? else {
        return Ok(None);
    };
    let Some(pieces) = Pieces::of(&entry) else {
        return Ok(Some(entry));
    };
    let mut whole = String::new();
    for account in pieces.accounts(name) {
        let piece = vault
            .read(service, &account)
            .map_err(refused)?
            .ok_or_else(|| Error::damaged("a piece of the secret is missing"))?;
        whole.push_str(&piece);
    }
    Ok(Some(whole))
}

fn refused(error: Error) -> Error {
    if error.code == Code::NotFound {
        Error::failed(error.message)
    } else {
        error
    }
}

fn reachable<'a>(caller: &'a str, plugin: Option<&'a str>) -> Result<&'a str> {
    let Some(other) = plugin else {
        return Ok(caller);
    };
    if other == caller {
        return Ok(caller);
    }
    check_plugin(other)?;
    if !is_other_plugin(other) {
        return Err(Error::protected("that is not the id of a plugin"));
    }
    Ok(other)
}

fn is_other_plugin(id: &str) -> bool {
    let Some((author, name)) = id.strip_prefix('@').and_then(|rest| rest.split_once('/')) else {
        return false;
    };
    !author.is_empty()
        && !name.is_empty()
        && !name.contains('/')
        && !id.bytes().any(|byte| byte.is_ascii_uppercase())
}

fn check_plugin(plugin: &str) -> Result<()> {
    let fits = (1..=MAX_PLUGIN_LENGTH).contains(&plugin.len())
        && plugin
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@/._~-".contains(c))
        && !plugin.starts_with(['.', '/'])
        && !plugin.contains("..");
    if fits {
        Ok(())
    } else {
        Err(Error::invalid("that is not a plugin id"))
    }
}

fn check_name(name: &str) -> Result<()> {
    if name_fits(name) {
        Ok(())
    } else {
        Err(Error::invalid(
            "a name is 1 to 64 letters, digits, '.', '_' or '-', starting with a letter or digit",
        ))
    }
}

#[cfg(test)]
mod tests;
