use std::{collections::HashMap, sync::PoisonError};

use app_kernel::{
    Kernel, KeyError, KeySnapshot, Plugin, Status, SwitchError, SwitchSnapshot, same_key,
};
use KeyError::{Busy, Conflict, Unavailable};

use super::{Desk, named, plugin_switch};
use crate::{Card, Command, FreshFacts, NotFree, PluginSwitches, island_keys};

mod receipt;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq)]
enum Origin {
    Builtin,
    Plugin(SwitchSnapshot, KeySnapshot),
    Blocked(KeyError),
}

#[derive(Clone, Debug)]
pub struct CommandKey {
    row: Command,
    origin: Origin,
    written_from: Option<KeySnapshot>,
}

impl PartialEq for CommandKey {
    fn eq(&self, other: &Self) -> bool {
        self.origin == other.origin && self.row == other.row
    }
}

impl CommandKey {
    pub fn row(&self) -> &Command {
        &self.row
    }

    pub fn is_builtin(&self) -> bool {
        matches!(self.origin, Origin::Builtin)
    }

    pub fn snapshot(&self) -> Result<&KeySnapshot, KeyError> {
        match &self.origin {
            Origin::Plugin(_, key) => Ok(key),
            Origin::Builtin => Err(Unavailable),
            Origin::Blocked(reason) => Err(reason.clone()),
        }
    }

    fn plugin(owner: &SwitchSnapshot, key: &KeySnapshot, refused: &[NotFree]) -> Self {
        let row = Command::from_parts(
            key.plugin(),
            key.plugin_title().clone(),
            key.command(),
            key.key(),
            key.default_key(),
            key.held_by(),
            refused,
        );
        Self { row, origin: Origin::Plugin(owner.clone(), key.clone()), written_from: None }
    }
}

type Owners = HashMap<String, Result<SwitchSnapshot, KeyError>>;
type Positions<'a> = HashMap<(&'a str, &'a str), Option<usize>>;

#[derive(Default)]
pub struct CommandKeys {
    rows: Vec<CommandKey>,
    owners: Option<Owners>,
}

impl CommandKeys {
    pub(crate) fn read_only(commands: &[Command]) -> Self {
        let rows = commands.iter().cloned()
            .map(|row| {
                let origin = if row.plugin == island_keys::OWNER { Origin::Builtin } else { Origin::Blocked(Unavailable) };
                CommandKey { row, origin, written_from: None }
            })
            .collect();
        Self { rows, owners: None }
    }

    pub fn available(&self) -> bool {
        self.owners.is_some()
    }

    pub fn rows(&self) -> &[CommandKey] {
        &self.rows
    }

    pub fn for_plugin(
        &self,
        original: &SwitchSnapshot,
    ) -> Result<impl Iterator<Item = &CommandKey>, KeyError> {
        let owners = self.owners.as_ref().ok_or(Unavailable)?;
        let current = owner(owners, original.id())?;
        if !original.same_installation(current) {
            return Err(Conflict);
        }
        Ok(self.rows.iter().filter(move |key| key.row.plugin == current.id()))
    }

    pub fn current_for(&self, original: &CommandKey) -> Result<&CommandKey, KeyError> {
        let Origin::Plugin(installed, before) = &original.origin else {
            return Err(Unavailable);
        };
        let current = self.for_plugin(installed)?
            .find(|key| key.row.id == before.command().id)
            .ok_or(Unavailable)?;
        let now = current.snapshot()?;
        if before.command() != now.command() || before.runtime() != now.runtime() {
            return Err(Conflict);
        }
        Ok(current)
    }
}

fn owner<'a>(owners: &'a Owners, plugin: &str) -> Result<&'a SwitchSnapshot, KeyError> {
    owners.get(plugin).ok_or(Unavailable)?.as_ref().map_err(Clone::clone)
}

fn installation(
    card: &Card,
    switches: &PluginSwitches,
    latest: Option<&(Plugin, SwitchSnapshot)>,
    positions: &Positions<'_>,
) -> Result<SwitchSnapshot, KeyError> {
    let first = switches.for_card(card).map_err(|reason| match reason {
        SwitchError::Busy => Busy,
        SwitchError::Conflict => Conflict,
        _ => Unavailable,
    })?;
    let (plugin, last) = latest.ok_or(Unavailable)?;
    if last.update_pending() || matches!(card.status, Status::Updating) || matches!(plugin.status, Status::Updating) {
        return Err(Busy);
    }
    if !first.same_installation(last) {
        return Err(Conflict);
    }
    let manifest = plugin.manifest.as_ref().ok_or(Unavailable)?;
    let inactive = |status: &Status| {
        matches!(status, Status::Broken { .. } | Status::Off { .. } | Status::NotNeeded)
    };
    let disabled = |state: &SwitchSnapshot| !state.saved_on() || state.paused() || state.runtime_blocked();
    if inactive(&card.status) || inactive(&plugin.status) || disabled(first) || disabled(last) {
        return Err(Unavailable);
    }
    if manifest.commands.iter().any(|cmd| !positions.contains_key(&(card.plugin.as_str(), cmd.id.as_str()))) {
        return Err(Conflict);
    }
    Ok(first.clone())
}

fn pair(
    fresh: &mut FreshFacts,
    switches: &PluginSwitches,
    snapshots: &[KeySnapshot],
    latest: Vec<(Plugin, SwitchSnapshot)>,
    refused: &[NotFree],
) -> CommandKeys {
    let mut positions = Positions::new();
    for (index, row) in fresh.facts.commands.iter().enumerate() {
        positions.entry((row.plugin.as_str(), row.id.as_str()))
            .and_modify(|position| *position = None)
            .or_insert(Some(index));
    }
    let latest: HashMap<_, _> = latest.into_iter()
        .map(|pair| (pair.0.id.clone(), pair))
        .collect();
    let owners: Owners = fresh.facts.cards.iter().map(|card| {
        let installed = installation(card, switches, latest.get(card.plugin.as_str()), &positions);
        (card.plugin.clone(), installed)
    }).collect();
    let mut captured = vec![None; fresh.facts.commands.len()];
    for key in snapshots {
        if let Some(&Some(index)) = positions.get(&(key.plugin(), key.command().id.as_str()))
            && let Ok(installed) = owner(&owners, key.plugin())
        {
            captured[index] = Some((installed, key));
        }
    }
    let rows = fresh.facts.commands.iter_mut().zip(captured).map(|(row, entry)| {
        if let Some((installed, key)) = entry {
            let paired = CommandKey::plugin(installed, key, refused);
            row.clone_from(paired.row());
            return paired;
        }
        let origin = match row.plugin.as_str() {
            island_keys::OWNER => Origin::Builtin,
            plugin => Origin::Blocked(owner(&owners, plugin).err().unwrap_or(Unavailable)),
        };
        CommandKey { row: row.clone(), origin, written_from: None }
    }).collect();
    CommandKeys { rows, owners: Some(owners) }
}

pub(super) fn read(desk: &Desk) -> (FreshFacts, PluginSwitches, CommandKeys) {
    let (mut fresh, switches) = plugin_switch::read(desk);
    let keys = match desk.plugin_kernel() {
        Some(kernel) if fresh.facts.trouble.is_running => {
            let snapshots = kernel.key_snapshots();
            let latest = kernel.plugins_with_switches();
            pair(&mut fresh, &switches, &snapshots, latest, &desk.refused_keys())
        }
        _ => CommandKeys::read_only(&fresh.facts.commands),
    };
    (fresh, switches, keys)
}

impl Desk {
    fn refused_keys(&self) -> Vec<NotFree> {
        self.not_free.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(super) fn commands(&self, kernel: &Kernel, plugins: &[Plugin]) -> Vec<Command> {
        let refused = self.refused_keys();
        let titles: HashMap<_, _> = plugins.iter().filter_map(|plugin| {
            Some((plugin.id.as_ref(), &plugin.manifest.as_ref()?.title))
        }).collect();
        let title = |id: &str| {
            if id == island_keys::OWNER {
                return island_keys::title();
            }
            titles.get(id).copied().cloned().unwrap_or_else(|| named(id))
        };
        let all = kernel.commands();
        let holders: HashMap<_, _> = all.iter().filter(|one| one.holds_key).filter_map(|one| {
            Some((same_key(one.key.as_deref()?)?, &one.command.title))
        }).collect();
        all.iter().map(|one| {
            let key = one.key.as_deref();
            let held_by = key.filter(|_| !one.holds_key).and_then(same_key)
                .and_then(|key| holders.get(&key).copied());
            Command::from_parts(
                &one.plugin,
                title(&one.plugin),
                &one.command,
                key,
                one.command.key.as_deref(),
                held_by,
                &refused,
            )
        }).collect()
    }
}
