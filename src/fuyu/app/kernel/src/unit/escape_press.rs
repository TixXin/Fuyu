use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{Point, Surface, UserAct, view::Action};
use tokio::{sync::mpsc::WeakUnboundedSender, time::Instant};

use super::{ActOrigin, Msg, Phase, Status, Unit, WindowBinding};
use crate::{
    AnswerOutcome::{self, NotQueued, Stale},
    Kernel, Package, PluginState, WindowSource, cause::Cause, lock, shared::{Book, Shared, UnitHandle},
};

#[cfg(test)]
mod tests;

pub(super) struct Source {
    plugin: Arc<str>,
    surface: Surface,
    owner: Weak<Package>,
    since: u64,
    channel: WeakUnboundedSender<Msg>,
    window: Option<WindowSource>,
}

fn declared(package: &Package, surface: &Surface) -> bool {
    if surface.instance.is_some() { return false; }
    let id = match surface.point {
        Point::IslandPage => surface.id.as_str(),
        Point::Window => match surface.id.split_once('#') {
            Some((id, name)) if !name.is_empty() && name.len() <= 64
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) => id,
            Some(_) => return false,
            None => &surface.id,
        },
        _ => return false,
    };
    !id.is_empty() && package.manifest.points.iter()
        .filter(|point| point.kind == surface.point && point.id == id).count() == 1
}

impl Source {
    fn target<'a>(&self, shared: &Shared, book: &'a Book) -> Option<&'a UnitHandle> {
        let plugin = &*self.plugin;
        let (package, unit) = book.press_candidate(plugin)?;
        let entry = book.roster.plugins.get(plugin)?;
        let manifest = &package.manifest;
        if shared.closing.load(Ordering::SeqCst) || self.window.as_ref().is_some_and(|window| !window.is_alive())
            || !self.owner.ptr_eq(&Arc::downgrade(package)) || self.since != entry.since
            || package.id != self.plugin || manifest.id != plugin || manifest.runtime != entry.runtime
            || manifest.version != entry.version || package.folder != shared.packages().join(&entry.folder)
            || book.hunting.now().is_some_and(|hunt| hunt.paused.iter().any(|id| id == plugin))
            || unit.tx.is_closed() || !unit.tx.same_channel(&self.channel.upgrade()?)
        {
            return None;
        }
        Some(unit)
    }

    fn post(self: &Arc<Self>, shared: &Shared, action: &Action, pressed: Instant) -> Result<(), AnswerOutcome> {
        if action.is_empty() || action.read::<serde::de::IgnoredAny>().is_none() {
            return Err(Stale);
        }
        let book = shared.book.try_lock().map_err(|_| NotQueued)?;
        let unit = self.target(shared, &book).ok_or(Stale)?;
        let status = unit.status.try_lock().map_err(|_| NotQueued)?;
        if !matches!(*status, Status::Running | Status::Idle | Status::Starting) {
            return Err(Stale);
        }
        let origin = ActOrigin {
            owner: self.owner.clone(), pressed: Some(pressed), window: Some(WindowBinding::Escape(self.clone())),
        };
        unit.tx.send(Msg::Act {
            surface: self.surface.clone(), act: UserAct::new(action.clone()), seal: String::new(), origin: Some(origin),
        }).map_err(|_| NotQueued)
    }
}

impl Kernel {
    pub fn bind_escape(
        &self, plugin: &str, expected: &PluginState, surface: Surface, window: Option<WindowSource>,
    ) -> Option<impl Fn(&Action, Instant) -> Result<(), AnswerOutcome> + Send + Sync + use<>> {
        let book = lock(&self.0.book);
        let (package, unit) = book.press_candidate(plugin)?;
        if expected.matches_manifest(&package.manifest) != Some(true)
            || expected.runtime != package.manifest.runtime || expected.version.as_ref() != Some(&package.manifest.version)
            || (surface.point == Point::Window) != window.is_some() || !declared(package, &surface)
        {
            return None;
        }
        let source = Arc::new(Source {
            plugin: package.id.clone(), surface, window, owner: Arc::downgrade(package),
            channel: unit.tx.downgrade(), since: expected.since,
        });
        source.target(&self.0, &book)?;
        let shared = Arc::downgrade(&self.0);
        Some(move |action: &Action, pressed: Instant| {
            let shared = shared.upgrade().ok_or(Stale)?;
            source.post(&shared, action, pressed)
        })
    }
}

impl ActOrigin {
    pub(super) fn is_escape(&self) -> bool {
        matches!(self.window, Some(WindowBinding::Escape(_)))
    }
}

impl Unit {
    pub(super) fn owns_escape(&self, surface: &Surface, origin: &ActOrigin, book: &Book) -> bool {
        let Some(WindowBinding::Escape(source)) = &origin.window else { return false };
        origin.pressed.is_some() && source.plugin == self.id && source.surface == *surface
            && origin.matches(self.package.as_ref()) && source.owner.ptr_eq(&origin.owner)
            && self.taking_answers() && (self.held.is_none() || matches!(self.phase, Phase::Starting { .. }))
            && source.target(&self.shared, book).is_some_and(|unit| {
                unit.tx.same_channel(&self.tx) && Arc::ptr_eq(&unit.status, &self.status)
            })
    }

    pub(super) fn commit_escapes(
        &mut self, texts: &mut [String], pending: Vec<(usize, u64, Surface, ActOrigin)>,
    ) -> bool {
        if pending.is_empty() { return false; }
        let shared = self.shared.clone();
        let book = lock(&shared.book);
        let mut removed = false;
        for (index, seq, surface, origin) in pending {
            if !self.owns_escape(&surface, &origin, &book) {
                texts[index].clear();
                removed = true;
                continue;
            }
            let cause = Cause { by_user: origin.pressed, ..Cause::default() };
            if cause.is_by_user() {
                self.user_at = self.user_at.max(origin.pressed);
                self.unopened = false;
            }
            self.causes.remember(seq, cause);
        }
        removed
    }
}
