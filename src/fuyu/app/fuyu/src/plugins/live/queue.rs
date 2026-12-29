use std::{collections::VecDeque, sync::Arc, time::Duration};

use app_kit::slider::{SlideId, SlidePhase};
use app_render::DriveValue;
use gpui::{App, EntityId};

use super::{At, Bindings, Bridge, Key, Point, Watcher};

pub(super) struct Input {
    pub(super) at: At,
    entity: EntityId,
    binding: u64,
    pub(super) writer: Arc<str>,
    slide: Option<SlideId>,
    pub(super) from: Option<f32>,
    pub(super) value: f64,
    pub(super) finished: bool,
}

impl Input {
    fn belongs_to(&self, at: &At, writer: &Arc<str>, slide: Option<SlideId>) -> bool {
        self.slide == slide && self.at == *at && Arc::ptr_eq(&self.writer, writer)
    }
}

enum Next {
    Wait,
    Write(Input),
}

#[derive(Default)]
pub(super) struct Pending {
    id: u64,
    writing: bool,
    finals: VecDeque<Input>,
    moving: Vec<Input>,
}

impl Pending {
    fn push(&mut self, input: Input) {
        if input.finished {
            self.finals.push_back(input);
            self.moving.clear();
        } else {
            self.moving.retain(|prior| !prior.belongs_to(&input.at, &input.writer, input.slide));
            self.moving.push(input);
        }
    }

    fn has_final(&self) -> bool {
        !self.finals.is_empty()
    }

    pub(super) fn retain(&mut self, keep: impl Fn(&Input) -> bool) -> bool {
        self.finals.retain(&keep);
        self.moving.retain(keep);
        self.writing || self.has_final() || !self.moving.is_empty()
    }
}

impl Watcher {
    fn owns(&self, id: SlideId, writer: &Arc<str>) -> bool {
        self.slides.get(&id).is_some_and(|active| Arc::ptr_eq(active, writer))
    }
}

impl Bridge {
    fn current_watcher(&self, at: &At, watcher: &Watcher) -> bool {
        if at.surface.point == Point::Settings {
            return self.active(at) && watcher.page.upgrade().is_some();
        }
        self.face(at).is_some_and(|(page, _)| page.entity_id() == watcher.page.entity_id())
    }

    pub(super) fn input(&self, at: &At, channel: &Key, writer: Arc<str>, change: DriveValue, final_value: bool, cx: &mut App) -> Option<Input> {
        let mut bindings = self.bindings.borrow_mut();
        let Bindings { channels, pending, .. } = &mut *bindings;
        let source = channels.get_mut(channel)?;
        let Some(live) = source.writable() else {
            source.show(&channel.1, cx);
            return None;
        };
        let (value, origin, slide, finished) = match change {
            DriveValue::Form(value) => (value, live.value, None, final_value),
            DriveValue::Slide(event) => (event.value, event.origin, Some(event.id), event.phase == SlidePhase::Commit),
        };
        let watcher = source.watchers.get_mut(at).filter(|watcher| self.current_watcher(at, watcher))?;
        if *writer != channel.1 || !watcher.page.upgrade()?.read(cx).writers().accepts(&writer) {
            return None;
        }
        let valid = value.is_finite() && origin.is_none_or(f64::is_finite);
        if let DriveValue::Slide(event) = change {
            let id = event.id;
            let current = watcher.owns(id, &writer);
            match event.phase {
                SlidePhase::Start => {
                    if valid && event.start.is_finite() {
                        watcher.slides.retain(|other, _| other.control != id.control || *other == id);
                        watcher.slides.entry(id).or_insert(writer);
                    }
                    return None;
                }
                SlidePhase::Move => {}
                SlidePhase::Commit | SlidePhase::Cancel | SlidePhase::Unchanged => {
                    if current {
                        watcher.slides.remove(&id);
                    }
                    if !finished || !valid {
                        if let Some(queue) = pending.get_mut(channel)
                            && !queue.retain(|input| input.finished || !input.belongs_to(at, &writer, slide))
                        {
                            pending.remove(channel);
                        }
                        return None;
                    }
                }
            }
            if !current {
                return None;
            }
        }
        if !valid {
            return None;
        }
        Some(Input {
            at: at.clone(),
            entity: watcher.page.entity_id(),
            binding: watcher.binding,
            writer,
            slide,
            from: origin.map(|value| value as f32).filter(|value| value.is_finite()),
            value,
            finished,
        })
    }

    fn take_input(&self, channel: &Key, id: u64, waited: bool, cx: &App) -> Option<Next> {
        let mut bindings = self.bindings.borrow_mut();
        let Bindings { channels, pending, .. } = &mut *bindings;
        let queue = pending.get_mut(channel).filter(|queue| queue.id == id)?;
        if !waited && !queue.has_final() {
            return Some(Next::Wait);
        }
        let input = queue.finals.pop_front().or_else(|| {
            let source = channels.get(channel)?;
            source.writable()?;
            queue.moving.drain(..).rfind(|input| {
                source.watchers.get(&input.at).is_some_and(|watcher| {
                    watcher.binding == input.binding
                        && watcher.page.entity_id() == input.entity
                        && input.slide.is_none_or(|id| watcher.owns(id, &input.writer))
                        && self.current_watcher(&input.at, watcher)
                        && watcher.page.upgrade().is_some_and(|page| page.read(cx).writers().accepts(&input.writer))
                })
            })
        });
        let Some(input) = input else {
            pending.remove(channel);
            return None;
        };
        queue.writing = true;
        Some(Next::Write(input))
    }

    pub(super) fn queue(
        &self,
        channel: Key,
        input: Input,
        cx: &mut App,
        write: impl AsyncFn(&Key, Input) -> bool + 'static,
    ) {
        let mut bindings = self.bindings.borrow_mut();
        if let Some(queue) = bindings.pending.get_mut(&channel) {
            queue.push(input);
            return;
        }
        bindings.clock += 1;
        let id = bindings.clock;
        let mut wait = !input.finished;
        let mut queue = Pending { id, ..Pending::default() };
        queue.push(input);
        bindings.pending.insert(channel.clone(), queue);
        drop(bindings);
        let host = self.me.clone();
        cx.spawn(async move |cx| {
            loop {
                if wait {
                    cx.background_executor().timer(Duration::from_millis(16)).await;
                }
                let Some(next) = cx.update(|cx| host.upgrade().and_then(|bridge| bridge.take_input(&channel, id, wait, cx))) else { return };
                let Next::Write(input) = next else {
                    wait = true;
                    continue;
                };
                let succeeded = write(&channel, input).await;
                let Some(bridge) = host.upgrade() else { return };
                let mut bindings = bridge.bindings.borrow_mut();
                let Some(queue) = bindings.pending.get_mut(&channel).filter(|queue| queue.id == id) else { return };
                queue.writing = false;
                wait = !queue.has_final();
                let done = wait && queue.moving.is_empty();
                if done {
                    bindings.pending.remove(&channel);
                }
                drop(bindings);
                if !succeeded {
                    cx.update(|cx| {
                        if let Some(source) = bridge.bindings.borrow().channels.get(&channel) {
                            source.show(&channel.1, cx);
                        }
                    });
                }
                if done {
                    return;
                }
            }
        }).detach();
    }
}
