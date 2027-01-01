use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{Point, Surface, UserAct};
use tokio::{sync::mpsc::WeakUnboundedSender, time::Instant};

use super::{ActOrigin, Msg, Phase, Status, Unit, WindowBinding};
use crate::{Kernel, Package, PluginState, cause::Cause, lock, shared::{Book, Shared, UnitHandle}};

#[cfg(test)]
mod tests;

pub(super) struct Source {
    plugin: Arc<str>,
    surface: Surface,
    owner: Weak<Package>,
    channel: WeakUnboundedSender<Msg>,
    since: u64,
}

fn declared(package: &Package, surface: &Surface) -> bool {
    let id = match surface.point {
        Point::Window if surface.instance.is_none() => match surface.id.split_once('#') {
            Some((id, name)) if !name.is_empty() && name.len() <= 64
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) => id,
            Some(_) => return false,
            None => &surface.id,
        },
        Point::Widget if surface.instance.as_deref().is_some_and(|id| !id.is_empty() && id != "desktop/") => &surface.id,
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
        if shared.closing.load(Ordering::SeqCst) || entry.since != self.since
            || !self.owner.ptr_eq(&Arc::downgrade(package)) || package.id != self.plugin
            || manifest.id != plugin || manifest.runtime != entry.runtime || manifest.version != entry.version
            || package.folder != shared.packages().join(&entry.folder)
            || book.hunting.now().is_some_and(|hunt| hunt.paused.iter().any(|id| id == plugin))
            || unit.tx.is_closed() || !unit.tx.same_channel(&self.channel.upgrade()?)
        {
            return None;
        }
        Some(unit)
    }

    fn post(self: &Arc<Self>, shared: &Shared, act: UserAct, seal: String, pressed: Instant) -> Option<()> {
        if act.action.is_empty() {
            return None;
        }
        let book = shared.book.try_lock().ok()?;
        let unit = self.target(shared, &book)?;
        if !matches!(*unit.status.try_lock().ok()?, Status::Running | Status::Idle | Status::Starting) {
            return None;
        }
        let origin = ActOrigin {
            owner: self.owner.clone(), pressed: Some(pressed), window: Some(WindowBinding::Page(Arc::downgrade(self))),
        };
        unit.tx.send(Msg::Act { surface: self.surface.clone(), act, seal, origin: Some(origin) }).ok()
    }
}

impl Kernel {
    pub fn bind_page_press(
        &self, plugin: &str, expected: &PluginState, surface: Surface,
    ) -> Option<impl Fn(UserAct, String, Instant) -> bool + Send + Sync + use<>> {
        let book = lock(&self.0.book);
        let package = book.packages.get(plugin)?;
        if expected.matches_manifest(&package.manifest) != Some(true)
            || expected.runtime != package.manifest.runtime
            || expected.version.as_ref() != Some(&package.manifest.version)
            || !declared(package, &surface)
        {
            return None;
        }
        let source = Arc::new(Source {
            plugin: plugin.into(), surface, since: expected.since, owner: Arc::downgrade(package),
            channel: book.units.get(plugin)?.tx.downgrade(),
        });
        source.target(&self.0, &book)?;
        let shared = Arc::downgrade(&self.0);
        Some(move |act, seal, pressed| {
            shared.upgrade().is_some_and(|shared| source.post(&shared, act, seal, pressed).is_some())
        })
    }
}

impl ActOrigin {
    pub(super) fn is_page(&self) -> bool {
        matches!(self.window, Some(WindowBinding::Page(_)))
    }

    pub(super) fn native_window(self) -> Option<crate::WindowSource> {
        match self.window {
            Some(WindowBinding::Native(source)) => Some(source),
            _ => None,
        }
    }
}

impl Unit {
    pub(super) fn owns_page(&self, surface: &Surface, origin: &ActOrigin, book: &Book) -> bool {
        let Some(WindowBinding::Page(page)) = &origin.window else { return false };
        let Some(source) = page.upgrade() else { return false };
        origin.pressed.is_some() && self.id == source.plugin && source.surface == *surface
            && origin.matches(self.package.as_ref()) && self.taking_answers()
            && (self.held.is_none() || matches!(self.phase, Phase::Starting { .. }))
            && source.target(&self.shared, book).is_some_and(|unit| {
                unit.tx.same_channel(&self.tx) && Arc::ptr_eq(&unit.status, &self.status)
            })
    }

    pub(super) fn commit_pages(
        &mut self, texts: &mut [String], pending: Vec<(usize, u64, Surface, ActOrigin, String)>,
    ) -> bool {
        if pending.is_empty() { return false; }
        let shared = self.shared.clone();
        let book = lock(&shared.book);
        let mut removed = false;
        for (index, seq, surface, origin, seal) in pending {
            if !self.owns_page(&surface, &origin, &book) {
                texts[index].clear();
                removed = true;
                continue;
            }
            let mut cause = Cause { by_user: origin.pressed, ..Cause::default() };
            if cause.is_by_user() {
                self.user_at = self.user_at.max(origin.pressed);
                self.unopened = false;
                cause.click = Cause::by_a_press(seal).click;
            }
            self.causes.remember(seq, cause);
        }
        removed
    }
}

#[derive(Clone)]
pub struct PagePress {
    owner: Weak<Package>,
    pressed: Instant,
}

impl Kernel {
    pub fn page_press(&self, plugin: &str, expected: &PluginState) -> Option<PagePress> {
        let pressed = Instant::now();
        let book = lock(&self.0.book);
        let package = book.packages.get(plugin)?;
        (expected.matches_manifest(&package.manifest) == Some(true))
            .then(|| PagePress { owner: Arc::downgrade(package), pressed })
    }

    pub fn press_page(
        &self, plugin: &str, press: &PagePress, surface: Surface, act: UserAct, seal: String,
    ) -> bool {
        if self.0.closing.load(Ordering::SeqCst) {
            return false;
        }
        let book = lock(&self.0.book);
        let Some(package) = book.packages.get(plugin) else { return false };
        if !press.owner.ptr_eq(&Arc::downgrade(package)) || !book.roster.on(plugin) {
            return false;
        }
        let Some(unit) = book.units.get(plugin) else { return false };
        let origin = ActOrigin { owner: press.owner.clone(), pressed: Some(press.pressed), window: None };
        unit.tx.send(Msg::Act { surface, act, seal, origin: Some(origin) }).is_ok()
    }
}

impl ActOrigin {
    pub(super) fn is_unbound_page(&self, surface: &Surface) -> bool {
        self.window.is_none() && matches!(surface.point, Point::IslandPage | Point::Window | Point::Widget)
    }
}

impl Unit {
    pub(super) fn hear_page(&mut self, surface: Surface, act: UserAct, seal: String, origin: ActOrigin) {
        let current = lock(&self.shared.book).packages.get(self.id.as_ref())
            .is_some_and(|package| origin.owner.ptr_eq(&Arc::downgrade(package)));
        if !current {
            return;
        }
        let pressed = origin.pressed;
        if self.user(surface, act, seal, Some(origin)) {
            self.user_at = self.user_at.max(pressed);
            self.unopened = false;
        }
    }
}
