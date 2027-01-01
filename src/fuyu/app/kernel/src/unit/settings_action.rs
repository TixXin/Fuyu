use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{BlockKind, Command, Failure, Inbound, Manifest, SettingsBlock};
use tokio::{sync::mpsc, time::Instant};

use super::{Ask, Msg, Question, Queued, Status, Unit, not_ready};
use crate::{
    Kernel, Package, PluginState, cause::{Cause, recent}, lock,
    shared::{Book, Shared, UnitHandle},
};

mod gesture;
#[cfg(test)]
mod tests;

enum Source {
    Settings { block: String },
    Gesture(gesture::Gesture),
}

pub(crate) struct SettingsAction {
    owner: Weak<Package>,
    channel: mpsc::WeakUnboundedSender<Msg>,
    since: u64,
    source: Source,
    command: String,
    pressed: Instant,
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> Option<T> {
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn declaration<'a>(
    manifest: &'a Manifest, block: &str, command: &str,
) -> Result<(&'a SettingsBlock, &'a Command), Failure> {
    let invalid = || Failure::new(Failure::BAD_PARAMS, "invalid settings action");
    let row = unique(manifest.settings_blocks.iter().filter(|row| row.id == block)).ok_or_else(invalid)?;
    if block.is_empty() || command.is_empty() || row.kind != BlockKind::Action || row.command != command {
        return Err(invalid());
    }
    let known = unique(manifest.commands.iter().filter(|item| item.id == command)).ok_or_else(invalid)?;
    Ok((row, known))
}

impl SettingsAction {
    pub(crate) fn stale() -> Failure {
        Failure::new(Failure::PEER_GONE, "the original settings action is no longer available")
    }

    pub(crate) fn capture(
        shared: &Shared, plugin: &str, expected: &PluginState, block: &SettingsBlock, command: &Command,
    ) -> Result<(Arc<str>, Arc<Self>), Failure> {
        let pressed = Instant::now();
        let book = lock(&shared.book);
        let package = book.packages.get(plugin).ok_or_else(Self::stale)?;
        let unit = book.units.get(plugin).ok_or_else(Self::stale)?;
        let manifest = &package.manifest;
        if expected.matches_manifest(manifest) != Some(true)
            || expected.version.as_deref() != Some(manifest.version.as_str())
            || expected.runtime != manifest.runtime
        {
            return Err(Self::stale());
        }
        if !expected.saved_on() || expected.paused || expected.runtime_blocked || expected.update_pending
            || !matches!(expected.status, Some(Status::Idle | Status::Starting | Status::Running))
        {
            return Err(not_ready(plugin, "is not available"));
        }
        if declaration(manifest, &block.id, &command.id)? != (block, command) {
            return Err(Failure::new(Failure::BAD_PARAMS, "settings action does not match the manifest"));
        }
        let action = Self {
            owner: Arc::downgrade(package),
            channel: unit.tx.downgrade(),
            since: expected.since,
            source: Source::Settings { block: block.id.clone() },
            command: command.id.clone(),
            pressed,
        };
        action.current(shared, &book, plugin)?;
        Ok((package.id.clone(), Arc::new(action)))
    }

    fn matches(&self, package: Option<&Arc<Package>>) -> bool {
        package.is_some_and(|now| self.owner.ptr_eq(&Arc::downgrade(now)))
    }

    fn installed<'a>(
        shared: &Shared, book: &'a Book, plugin: &str,
    ) -> Result<(&'a Arc<Package>, &'a UnitHandle, u64), Failure> {
        let entry = book.roster.plugins.get(plugin).ok_or_else(Self::stale)?;
        let package = book.packages.get(plugin).ok_or_else(Self::stale)?;
        let unit = book.units.get(plugin).ok_or_else(Self::stale)?;
        let manifest = &package.manifest;
        if package.id.as_ref() != plugin || manifest.id != plugin
            || manifest.version != entry.version || manifest.runtime != entry.runtime
            || package.folder != shared.packages().join(&entry.folder)
            || unit.tx.is_closed()
        {
            return Err(Self::stale());
        }
        Ok((package, unit, entry.since))
    }

    fn current<'a>(&self, shared: &Shared, book: &'a Book, plugin: &str) -> Result<&'a UnitHandle, Failure> {
        let (package, unit, since) = Self::installed(shared, book, plugin)?;
        if !self.matches(Some(package)) || since != self.since
            || !unit.tx.same_channel(&self.channel.upgrade().ok_or_else(Self::stale)?)
        {
            return Err(Self::stale());
        }
        if shared.closing.load(Ordering::SeqCst) || book.press_target(plugin).is_none() {
            return Err(not_ready(plugin, "is not available"));
        }
        match &self.source {
            Source::Settings { block } => { declaration(&package.manifest, block, &self.command)?; }
            Source::Gesture(gesture) => { gesture.command(&package.manifest, &self.command)?; }
        }
        Ok(unit)
    }

    pub(crate) fn target(&self, shared: &Shared, plugin: &str) -> Result<mpsc::UnboundedSender<Msg>, Failure> {
        Ok(self.current(shared, &lock(&shared.book), plugin)?.tx.clone())
    }

    fn check(&self, unit: &Unit, book: &Book, ask: &Ask) -> Result<(), Failure> {
        let current = self.current(&unit.shared, book, &unit.id)?;
        if !self.matches(unit.package.as_ref()) || !current.tx.same_channel(&unit.tx)
            || !Arc::ptr_eq(&current.status, &unit.status)
        {
            return Err(Self::stale());
        }
        if !unit.taking_answers() {
            return Err(not_ready(&unit.id, "is not available"));
        }
        if ask.since.elapsed() >= unit.shared.limits.ask {
            return Err(Failure::new(Failure::TIMEOUT, "the settings action timed out"));
        }
        if ask.reply.is_closed() {
            return Err(Failure::new(Failure::CANCELLED, "the settings action was cancelled"));
        }
        Ok(())
    }

    pub(super) fn encode(&self, id: u64, unit: &Unit, ask: &Ask) -> Result<Inbound, Failure> {
        if let Source::Gesture(gesture) = &self.source && !gesture.delivers_command() {
            return Err(Self::stale());
        }
        self.check(unit, &lock(&unit.shared.book), ask)?;
        Ok(Inbound::Command { id, command: self.command.clone(), input: None })
    }
}

impl Unit {
    pub(super) fn check_settings_action(&self, ask: &Ask) -> Result<(), Failure> {
        let Question::SettingsAction(action) = &ask.question else { return Ok(()) };
        action.check(self, &lock(&self.shared.book), ask)?;
        if let Source::Gesture(gesture) = &action.source {
            gesture.admit(self, action)?;
        }
        Ok(())
    }

    pub(super) fn commit_settings_actions(
        &mut self, texts: &mut [String], pending: Vec<(usize, u64, Ask)>,
    ) -> (Vec<Arc<SettingsAction>>, bool) {
        let mut views = Vec::new();
        if pending.is_empty() { return (views, false); }
        let mut removed = false;
        let shared = self.shared.clone();
        let book = lock(&shared.book);
        for (index, id, ask) in pending {
            let Question::SettingsAction(action) = &ask.question else { unreachable!() };
            if let Err(failure) = action.check(self, &book, &ask) {
                texts[index].clear();
                removed = true;
                let _ = ask.reply.send(Err(failure));
                continue;
            }
            let cause = Cause { by_user: Some(action.pressed), ..Cause::default() };
            if cause.is_by_user() {
                self.user_at = self.user_at.max(cause.by_user);
                self.unopened = false;
                views.push(action.clone());
            }
            self.causes.remember(id, cause);
            self.sent(id, Queued::Ask(ask));
        }
        (views, removed)
    }

    pub(super) fn open_settings_actions(&self, views: Vec<Arc<SettingsAction>>) {
        let Some(package) = &self.package else { return };
        for action in views {
            let pressed = Some(action.pressed);
            let current = action.current(&self.shared, &lock(&self.shared.book), &self.id).is_ok();
            if current && recent(pressed) {
                match &action.source {
                    Source::Settings { .. } => {
                        Kernel(self.shared.clone()).open_intent(package, &action.command, &self.settings, pressed);
                    }
                    Source::Gesture(gesture) => gesture.open_page(self, &action),
                }
            }
        }
    }

    pub(super) fn discard_replaced_settings_actions(&mut self) {
        for queued in std::mem::take(&mut self.queue) {
            if let Queued::Ask(Ask { question: Question::SettingsAction(action), .. }) = &queued
                && !action.matches(self.package.as_ref())
            {
                queued.refuse(&SettingsAction::stale());
            } else {
                self.queue.push_back(queued);
            }
        }
    }
}
