use std::sync::{Arc, Weak};

use app_kernel::{DriveSource, DriveWriter};
use app_render::{DriveValue, Event as RenderEvent, Page};
use fuyu_api::Point;
use gpui::{App, Entity, EntityId};
use tokio::time::Instant;

use super::{AUDIO, At, Bridge, Input, Key, Msg, SCREEN, key};

pub(super) fn supported(at: &At) -> bool {
    matches!(at.surface.point, Point::Window | Point::IslandPage | Point::Widget)
}

pub(in crate::plugins) fn handles(at: &At, event: &RenderEvent) -> bool {
    supported(at) && matches!(event, RenderEvent::Drive { channel, .. }
        if !matches!(channel.as_ref(), AUDIO | SCREEN))
}

#[derive(Default)]
pub(super) struct Controls {
    source: Option<Weak<DriveSource>>,
    writers: Vec<(Arc<str>, Arc<DriveWriter>)>,
    writable: bool,
}

impl Controls {
    pub(super) fn replace(&mut self, source: Option<Weak<DriveSource>>) -> bool {
        match (&self.source, &source) {
            (None, None) => return false,
            (Some(old), Some(new)) if old.ptr_eq(new) => return false,
            _ => {}
        }
        self.writers.clear();
        self.source = source;
        true
    }

    pub(super) fn sync(&mut self, page: &Entity<Page>, name: &str, writable: bool, cx: &App) {
        self.writable = writable;
        if !writable {
            self.writers.clear();
            return;
        }
        let Some(source) = self.source.as_ref().and_then(Weak::upgrade) else {
            self.writers.clear();
            return;
        };
        let writers = page.read(cx).writers();
        self.writers.retain(|(ticket, _)| writers.accepts(ticket));
        for ticket in writers.active().filter(|ticket| ticket.as_ref() == name) {
            if self.get(ticket).is_none() && let Some(writer) = source.writer(ticket.clone()) {
                self.writers.push((ticket.clone(), writer));
            }
        }
    }

    pub(super) fn changed(&self, writable: bool) -> bool {
        self.source.is_some() && self.writable != writable
    }

    fn get(&self, ticket: &Arc<str>) -> Option<&Arc<DriveWriter>> {
        self.writers.iter().find(|(saved, _)| Arc::ptr_eq(saved, ticket)).map(|(_, writer)| writer)
    }
}

pub(super) struct Stamp {
    writer: Weak<DriveWriter>,
    at: Instant,
}

impl Stamp {
    pub(super) fn same_writer(&self, other: &Self) -> bool {
        self.writer.ptr_eq(&other.writer)
    }

    pub(super) fn current(&self, bridge: &Bridge, at: &At) -> bool {
        !bridge.recovery.closed() && bridge.active(at) && bridge.kernel().is_some_and(|kernel| {
            self.writer.upgrade().is_some_and(|writer| writer.accepts(&kernel, &at.plugin, &at.surface, self.at))
        })
    }
}

pub(in crate::plugins) struct Event {
    at: At,
    source: EntityId,
    writer: Arc<str>,
    value: DriveValue,
    final_value: bool,
    stamp: Stamp,
}

impl Bridge {
    pub(in crate::plugins) fn capture_slider(&self, at: &At, source: EntityId, event: RenderEvent) -> Option<Event> {
        let when = Instant::now();
        let RenderEvent::Drive { channel: writer, value, final_value } = event else { return None };
        let bindings = self.bindings.borrow();
        let channel = bindings.channels.get(&key(&at.plugin, &writer))?;
        channel.writable()?;
        let watcher = channel.watchers.get(at)?;
        if watcher.page.entity_id() != source { return None; }
        let stamp = Stamp { writer: Arc::downgrade(watcher.controls.get(&writer)?), at: when };
        stamp.current(self, at).then(|| Event { at: at.clone(), source, writer, value, final_value, stamp })
    }

    pub(in crate::plugins) fn tell_slider(&self, at: &At, source: EntityId, event: RenderEvent) {
        if let Some(input) = self.capture_slider(at, source, event) {
            drop(self.inbox.unbounded_send(Msg::Slider(input)));
        }
    }

    pub(in crate::plugins) fn receive_slider(&self, event: Event, cx: &mut App) {
        let Event { at, source, writer, value, final_value, stamp } = event;
        if self.face(&at).is_none_or(|(view, _)| view.entity_id() != source)
            || self.failed.borrow().contains(&at) || !stamp.current(self, &at)
        {
            return;
        }
        let channel = key(&at.plugin, &writer);
        let Some(input) = self.bound_input(&at, &channel, writer, (value, final_value), Some(stamp), cx) else { return };
        if input.finished {
            let mut bindings = self.bindings.borrow_mut();
            if bindings.pending.get_mut(&channel).is_some_and(|queue| !queue.finish(&input)) {
                bindings.pending.remove(&channel);
            }
            drop(bindings);
            self.post_slider(input);
        } else {
            self.queue_custom(channel, input, cx);
        }
    }

    pub(super) fn queue_custom(&self, channel: Key, input: Input, cx: &mut App) {
        let bridge = self.me.clone();
        let Some(kernel) = self.kernel() else { return };
        let kernel = Arc::downgrade(&kernel);
        self.queue(channel, input, cx, async move |channel: &Key, input: Input| {
            if supported(&input.at) {
                return bridge.upgrade().is_some_and(|bridge| bridge.post_slider(input));
            }
            let Some(kernel) = kernel.upgrade() else { return false };
            kernel.drive(&channel.0, channel.1.clone(), input.value, input.finished);
            true
        });
    }

    fn post_slider(&self, input: Input) -> bool {
        let Some(stamp) = input.stamp else { return false };
        let (Some(kernel), Some(writer)) = (self.kernel(), stamp.writer.upgrade()) else { return false };
        kernel.drive_checked(&writer, stamp.at, input.value, input.finished)
    }
}
