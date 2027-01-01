use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{Inbound, Point, Surface};
use tokio::{sync::mpsc::WeakUnboundedSender, time::Instant};

use super::{Msg, Queued, Status, Unit, is_fresh};
use crate::{Kernel, Package, PluginState, copy::Run, lock, shared::{Book, Shared, UnitHandle}};

#[cfg(test)]
mod tests;

pub struct DriveSource {
    plugin: Arc<str>,
    surface: Surface,
    since: u64,
    run: Weak<Run>,
    mailbox: WeakUnboundedSender<Msg>,
    instance: Option<Weak<()>>,
}

pub struct DriveWriter {
    source: Weak<DriveSource>,
    name: Arc<str>,
}

pub(crate) struct Input {
    writer: Weak<DriveWriter>,
    name: Arc<str>,
    value: f64,
    final_value: bool,
    at: Instant,
}

fn declared(package: &Package, surface: &Surface) -> bool {
    let id = match surface.point {
        Point::Window if surface.instance.is_none() => match surface.id.split_once('#') {
            Some((id, suffix)) if !suffix.is_empty() && suffix.len() <= 64
                && suffix.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) => id,
            Some(_) => return false,
            None => &surface.id,
        },
        Point::IslandPage if surface.instance.is_none() => &surface.id,
        Point::Widget if surface.instance.as_deref().is_some_and(|id| !id.is_empty() && id != "desktop/") => &surface.id,
        _ => return false,
    };
    !id.is_empty() && package.manifest.points.iter()
        .filter(|point| point.kind == surface.point && point.id == id).count() == 1
}

impl Kernel {
    pub fn bind_drive(
        &self, plugin: &str, expected: &PluginState, surface: Surface, instance: Option<Weak<()>>,
    ) -> Option<Arc<DriveSource>> {
        let desktop = surface.instance.as_deref().is_some_and(|id| id.starts_with("desktop/"));
        if desktop != instance.is_some() || !expected.saved_on() || expected.paused || expected.runtime_blocked {
            return None;
        }
        let book = lock(&self.0.book);
        let (package, unit) = book.press_candidate(plugin)?;
        if expected.matches_manifest(&package.manifest) != Some(true)
            || expected.runtime != package.manifest.runtime
            || expected.version.as_ref() != Some(&package.manifest.version)
            || !declared(package, &surface)
        {
            return None;
        }
        let run = Arc::downgrade(lock(&self.0.launched).get(plugin)?);
        let source = DriveSource {
            plugin: package.id.clone(), surface, since: expected.since, run, mailbox: unit.tx.downgrade(), instance,
        };
        source.target(&self.0, &book)?;
        Some(Arc::new(source))
    }

    pub fn drive_checked(&self, writer: &Arc<DriveWriter>, at: Instant, value: f64, final_value: bool) -> bool {
        let Some(source) = writer.source.upgrade() else { return false };
        let book = lock(&self.0.book);
        let Some(unit) = source.target(&self.0, &book) else { return false };
        if !value.is_finite() || !is_fresh(at) || at > Instant::now() { return false; }
        unit.tx.send(Msg::CheckedDrive(Input {
            writer: Arc::downgrade(writer), name: writer.name.clone(), value, final_value, at,
        })).is_ok()
    }
}

impl DriveSource {
    fn target<'a>(&self, shared: &Shared, book: &'a Book) -> Option<&'a UnitHandle> {
        let plugin = &*self.plugin;
        let (package, unit) = book.press_candidate(plugin)?;
        let entry = book.roster.plugins.get(plugin)?;
        let status = lock(&unit.status);
        let launched = lock(&shared.launched);
        let run = launched.get(plugin)?;
        if shared.closing.load(Ordering::SeqCst) || self.instance.as_ref().is_some_and(|id| id.strong_count() == 0)
            || entry.since != self.since || package.id != self.plugin || package.manifest.id != plugin
            || package.manifest.version != entry.version || package.manifest.runtime != entry.runtime
            || package.folder != shared.packages().join(&entry.folder)
            || book.hunting.now().is_some_and(|hunt| hunt.paused.iter().any(|id| id == plugin))
            || unit.tx.is_closed() || !unit.tx.same_channel(&self.mailbox.upgrade()?)
            || !matches!(*status, Status::Running) || !run.unit.ptr_eq(&Arc::downgrade(&unit.status))
            || !self.run.ptr_eq(&Arc::downgrade(run)) || !Arc::ptr_eq(package, &run.package)
            || run.stopping.load(Ordering::SeqCst)
        {
            return None;
        }
        Some(unit)
    }

    pub fn same_target(&self, next: &Self) -> bool {
        self.since == next.since && self.surface == next.surface && self.run.ptr_eq(&next.run)
            && self.mailbox.upgrade().zip(next.mailbox.upgrade()).is_some_and(|(a, b)| a.same_channel(&b))
            && match (&self.instance, &next.instance) {
                (Some(a), Some(b)) => a.ptr_eq(b),
                (None, None) => true,
                _ => false,
            }
    }

    fn current(&self, kernel: &Kernel, plugin: &str, surface: &Surface) -> bool {
        self.plugin.as_ref() == plugin && self.surface == *surface
            && self.target(&kernel.0, &lock(&kernel.0.book)).is_some()
    }

    pub fn writer(self: &Arc<Self>, name: Arc<str>) -> Option<Arc<DriveWriter>> {
        if name.is_empty() || name.len() > 256 || matches!(&*name, "audio.volume" | "screen.brightness") {
            return None;
        }
        Some(Arc::new(DriveWriter { source: Arc::downgrade(self), name }))
    }
}

impl DriveWriter {
    pub fn accepts(&self, kernel: &Kernel, plugin: &str, surface: &Surface, at: Instant) -> bool {
        self.source.upgrade().is_some_and(|source| source.current(kernel, plugin, surface)) && is_fresh(at)
    }
}

impl Input {
    pub(super) fn message(&self) -> Inbound {
        Inbound::Drive { name: self.name.to_string(), value: self.value, final_value: self.final_value }
    }
}

impl Unit {
    pub(super) fn owns_drive(&self, input: &Input) -> bool {
        if !self.open() || self.copy.is_none() || self.closing || self.trial.is_some() || self.rest.is_some() {
            return false;
        }
        let Some(writer) = input.writer.upgrade() else { return false };
        let Some(source) = writer.source.upgrade() else { return false };
        let Some(package) = self.package.as_ref() else { return false };
        let book = lock(&self.shared.book);
        self.id == source.plugin && Arc::ptr_eq(&writer.name, &input.name)
            && source.target(&self.shared, &book).is_some_and(|unit| {
                unit.tx.same_channel(&self.tx) && Arc::ptr_eq(&unit.status, &self.status)
            })
            && source.run.upgrade().is_some_and(|run| run.matches(&self.status, self.run, package))
            && is_fresh(input.at)
    }

    pub(super) fn receive_drive(&mut self, input: Input) {
        if self.owns_drive(&input) {
            self.queue.push_back(Queued::CheckedDrive(input));
        }
    }

    pub(super) fn discard_drives(&mut self) {
        self.queue.retain(|queued| !matches!(queued, Queued::CheckedDrive(_)));
    }

    pub(super) fn recheck_drives(&self, texts: &mut [String], drives: Vec<(usize, Input)>) -> bool {
        let mut removed = false;
        for (index, input) in drives {
            if !self.owns_drive(&input) {
                texts[index].clear();
                removed = true;
            }
        }
        removed
    }
}
